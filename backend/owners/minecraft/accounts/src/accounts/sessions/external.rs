// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Keep credential writes and changes to the active connection under the same account lock.
use super::super::{
    AccountError,
    document::{Grant, Root, Transaction},
};
use super::AccountService;
use super::sakurafrp::{profile, valid_key};
use super::{
    grants::{Profile, Slot, State, Verified},
    shimu,
};
use axlauncher_network_spi::auth::{ApiKey, AuthNetwork};
use axlauncher_spi::{Cancellation, credentials::CredentialStore};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

use crate::external::*;
use crate::rooms::grant_lease;
/// Timeout for exchanging an external session token.
const EXCHANGE_TIMEOUT: std::time::Duration = Duration::from_secs(300);

impl From<AccountError> for Failure {
    fn from(_: AccountError) -> Self {
        Self::Storage
    }
}

type Result<T> = std::result::Result<T, Failure>;

impl<S: CredentialStore> AccountService<S> {
    fn with_grants<T>(
        &self,
        apply: impl FnOnce(&mut State, &mut Transaction<'_>) -> Result<T>,
    ) -> Result<T> {
        let mut tx = self.file.lock()?;
        let mut state = self.external.lock().map_err(|_| Failure::Unavailable)?;
        state.sakura.reconcile(tx.current(), Provider::SakuraFrp);
        state.shimu.reconcile(tx.current(), Provider::Shimu);
        apply(&mut state, &mut tx)
    }

    fn list_connections(&self) -> Result<(Outcome, bool)> {
        self.with_grants(|state, tx| {
            let rows = [Provider::SakuraFrp, Provider::Shimu]
                .map(|provider| self.summary(state.slot(provider), tx.current(), provider));
            Ok((Outcome::Connections(rows), false))
        })
    }

    pub(crate) async fn external(
        &self,
        command: Command,
        network: &impl AuthNetwork,
        cancel: &Cancellation,
    ) -> Result<(Outcome, bool)> {
        if !cancel.is_pending() {
            return Ok((Outcome::Cancelled, false));
        }
        let Some(provider) = command.provider() else {
            return self.list_connections();
        };
        match command {
            Command::Check(id) => self.check(id, network, cancel).await,
            Command::Wait(id) => {
                let login = self.with_grants(|state, _| state.slot(provider).take_login(id))?;
                self.authorize(id, cancel, exchange(login, network)).await
            }
            Command::Submit(id, secret) if provider == Provider::SakuraFrp => {
                self.with_grants(|state, _| state.sakura.check_prompt(id))?;
                self.authorize(id, cancel, submit_key(secret, network))
                    .await
            }
            other => {
                self.with_grants(|state, tx| self.local(other, state.slot(provider), tx, cancel))
            }
        }
    }

    fn local(
        &self,
        command: Command,
        state: &mut Slot,
        tx: &mut Transaction<'_>,
        cancel: &Cancellation,
    ) -> Result<(Outcome, bool)> {
        let _lease = match command {
            Command::Disconnect(id) if id.provider() == Provider::SakuraFrp => {
                Some(grant_lease(&self.file.paths, None)?)
            }
            Command::Temporary(id) | Command::Confirm(id) if id.0 == Provider::SakuraFrp => {
                let candidate = state
                    .pending(id)?
                    .candidate
                    .as_ref()
                    .ok_or(Failure::Changed)?;
                Some(grant_lease(
                    &self.file.paths,
                    Some(&candidate.grant.user_id),
                )?)
            }
            _ => None,
        };
        match command {
            Command::Begin(provider) => Ok((state.begin(provider, tx.current())?, false)),
            Command::Cancel(id) => {
                state.cancel(id);
                Ok((Outcome::Cancelled, false))
            }
            Command::Temporary(id) => self.use_once(id, state, cancel),
            Command::Confirm(id) => self.confirm(state, tx, id, cancel),
            Command::Disconnect(id) => self.disconnect(id, state, tx, cancel),
            _ => Err(Failure::Changed),
        }
    }

    async fn authorize(
        &self,
        id: AttemptId,
        cancel: &Cancellation,
        verify: impl Future<Output = Result<Verified>>,
    ) -> Result<(Outcome, bool)> {
        let verified = tokio::select! {
            ()=cancel.cancelled()=>return Ok((Outcome::Cancelled,false)),
            result=verify=>result?,
        };
        if !cancel.is_pending() {
            return Ok((Outcome::Cancelled, false));
        }
        self.with_grants(|state, tx| state.slot(id.0).review(id, tx.current(), verified))
    }
    fn disconnect(
        &self,
        id: ConnectionId,
        state: &mut Slot,
        tx: &mut Transaction<'_>,
        cancel: &Cancellation,
    ) -> Result<(Outcome, bool)> {
        state.verify(tx.current(), id)?;
        if !cancel.begin_commit() {
            return Ok((Outcome::Cancelled, false));
        }
        state.attempt = None;
        if state.temporary.take().is_some() {
            return Ok(finished(false, false));
        }
        tx.update(|root| {
            root.set_grant(id.0, None);
            Ok(())
        })?;
        Ok(finished(true, self.cleanup_grants(tx)))
    }
    fn use_once(
        &self,
        id: AttemptId,
        state: &mut Slot,
        cancel: &Cancellation,
    ) -> Result<(Outcome, bool)> {
        let attempt = state.pending(id)?;
        if !attempt.allow_temporary {
            return Err(Failure::Changed);
        }
        if !cancel.begin_commit() {
            return Ok((Outcome::Cancelled, false));
        }
        state.temporary = attempt.candidate.take();
        state.attempt = None;
        Ok(finished(false, false))
    }
    fn summary(&self, state: &Slot, root: &Root, provider: Provider) -> Connection {
        let Some(grant) = state.current(root, provider) else {
            return Connection::empty(provider);
        };
        let temporary = state.temporary.is_some();
        let status = if grant.expires.is_some_and(|expiry| expiry <= now()) {
            Status::Expired
        } else if !temporary && self.stored_key(grant).is_err() {
            Status::CredentialUnavailable
        } else if grant.restricted {
            Status::Restricted
        } else {
            Status::Connected
        };
        Connection {
            provider,
            name: Some(grant.name.clone()),
            id: Some(ConnectionId(provider, grant.generation)),
            status,
            temporary,
        }
    }

    pub(crate) fn room_access(
        &self,
        dns: axlauncher_network::DnsResolution,
    ) -> std::result::Result<crate::rooms::Access, crate::rooms::Error> {
        use crate::rooms::{Access, Error};
        let lease =
            axlauncher_storage::rooms::Lease::sakura(&self.file.paths).map_err(|_| Error::Busy)?;
        let (user, generation, key) = self
            .with_grants(|state, tx| {
                let grant = state
                    .sakura
                    .current(tx.current(), Provider::SakuraFrp)
                    .ok_or(Failure::Credential)?;
                let key = match &state.sakura.temporary {
                    Some(candidate) => candidate.key.clone(),
                    None => self.stored_key(grant)?,
                };
                Ok((grant.user_id.clone(), grant.generation, key))
            })
            .map_err(|_| Error::Login)?;
        Access::new(lease, user, generation, key, dns)
    }

    fn stored_key(&self, grant: &Grant) -> Result<ApiKey> {
        self.store
            .read(&grant.credential.name())
            .ok()
            .flatten()
            .and_then(|s| valid_key(&s).ok())
            .ok_or(Failure::Credential)
    }

    fn confirm(
        &self,
        state: &mut Slot,
        tx: &mut Transaction<'_>,
        id: AttemptId,
        cancel: &Cancellation,
    ) -> Result<(Outcome, bool)> {
        let attempt = state.pending(id)?;
        let candidate = attempt.candidate.as_ref().ok_or(Failure::Changed)?;
        let key = candidate.grant.credential;
        tx.update(|root| {
            root.retire([key]);
            Ok(())
        })?;
        if let Err(error) = key.save(&self.store, candidate.key.expose_secret()) {
            tracing::warn!(%error, "Could not persist the external connection");
            self.cleanup_grants(tx);
            attempt.allow_temporary = true;
            return Ok((Outcome::OfferTemporary(id), false));
        }
        if !cancel.begin_commit() {
            self.cleanup_grants(tx);
            state.attempt = None;
            return Ok((Outcome::Cancelled, false));
        }
        tx.update(|root| {
            root.set_grant(id.0, Some(candidate.grant.clone()));
            root.activate(key);

            Ok(())
        })?;
        state.temporary = None;
        state.attempt = None;
        Ok(finished(true, self.cleanup_grants(tx)))
    }

    fn connection_key(&self, slot: &Slot, root: &Root, id: ConnectionId) -> Result<Option<ApiKey>> {
        let grant = slot.verify(root, id)?;
        if grant.expires.is_some_and(|expiry| expiry <= now()) {
            return Ok(None);
        }
        match &slot.temporary {
            Some(candidate) => Ok(Some(candidate.key.clone())),
            None => self.stored_key(&grant).map(Some),
        }
    }
    async fn check(
        &self,
        id: ConnectionId,
        network: &impl AuthNetwork,
        cancel: &Cancellation,
    ) -> Result<(Outcome, bool)> {
        let key =
            self.with_grants(|state, tx| self.connection_key(state.slot(id.0), tx.current(), id))?;
        let Some(key) = key else {
            return Ok(finished(false, false));
        };
        let response = tokio::select! {
            ()=cancel.cancelled()=>return Ok((Outcome::Cancelled,false)),
            result=fetch_profile(id.0,network,&key)=>result,
        };
        self.with_grants(|state, tx| update_checked(state.slot(id.0), tx, id, response, cancel))
    }

    fn cleanup_grants(&self, tx: &mut Transaction<'_>) -> bool {
        tx.cleanup_retired(None, |key| self.store.remove(&key.name()).is_ok())
            .is_err()
            || tx.current().has_retired()
    }
}

fn finished(committed: bool, cleanup_pending: bool) -> (Outcome, bool) {
    (Outcome::Finished { cleanup_pending }, committed)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

async fn exchange(
    (login, created): (shimu::Login, Instant),
    network: &impl AuthNetwork,
) -> Result<Verified> {
    let remaining = EXCHANGE_TIMEOUT.saturating_sub(created.elapsed());
    let token = tokio::time::timeout(remaining, login.exchange(network))
        .await
        .map_err(|_| Failure::TimedOut)??;
    let expires = now()
        .checked_add(token.lifetime)
        .ok_or(Failure::Unavailable)?;
    Ok(Verified {
        profile: Profile {
            id: token.user.user_id,
            name: token.user.user_name,
            restricted: false,
        },
        key: token.key,
        expires: Some(expires),
    })
}

async fn fetch_profile(
    provider: Provider,
    network: &impl AuthNetwork,
    key: &ApiKey,
) -> Result<Profile> {
    match provider {
        Provider::Shimu => {
            let user = shimu::profile(network, key).await?;
            Ok(Profile {
                id: user.user_id,
                name: user.user_name,
                restricted: false,
            })
        }
        Provider::SakuraFrp => {
            let info = profile(network, key).await?;
            Ok(Profile {
                id: info.id,
                name: info.name,
                restricted: info.ban.is_some(),
            })
        }
    }
}

fn update_checked(
    state: &mut Slot,
    tx: &mut Transaction<'_>,
    id: ConnectionId,
    response: Result<Profile>,
    cancel: &Cancellation,
) -> Result<(Outcome, bool)> {
    let mut grant = state.verify(tx.current(), id)?;
    let original = grant.clone();
    match response {
        Ok(info) if info.id.to_string() == grant.user_id => {
            grant.name = info.name;
            grant.restricted = info.restricted;
        }
        Ok(_) | Err(Failure::InvalidKey) => grant.expires = Some(0),
        Err(reason) => return Err(reason),
    }
    if grant == original {
        return Ok(finished(false, false));
    }
    if !cancel.begin_commit() {
        return Ok((Outcome::Cancelled, false));
    }
    grant.generation = Uuid::new_v4();
    if let Some(candidate) = state.temporary.as_mut() {
        candidate.grant = grant;
        return Ok(finished(false, false));
    }
    tx.update(|root| {
        root.set_grant(id.0, Some(grant));
        Ok(())
    })?;
    Ok(finished(true, false))
}

async fn submit_key(secret: String, network: &impl AuthNetwork) -> Result<Verified> {
    let key = valid_key(&secret)?;
    let profile = fetch_profile(Provider::SakuraFrp, network, &key).await?;
    Ok(Verified {
        profile,
        key,
        expires: None,
    })
}
