// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Account grants are owned by this service. Only summaries and disposable attempt IDs
//! travel back across the desktop boundary.
use super::super::{
    AccountError, CredentialRef,
    document::{Grant, Root, Transaction},
};
use super::AccountService;
use super::sakurafrp::{UserInfo, profile, valid_key};
use axlauncher_network_spi::auth::{ApiKey, AuthNetwork};
use axlauncher_spi::{Cancellation, credentials::CredentialStore};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

use crate::external::*;
impl From<AccountError> for Failure {
    fn from(_: AccountError) -> Self {
        Self::Storage
    }
}

type Result<T> = std::result::Result<T, Failure>;

#[derive(Default)]
pub(super) struct State {
    attempt: Option<Attempt>,
    temporary: Option<Candidate>,
}

struct Attempt {
    id: AttemptId,
    created: Instant,
    target: Option<Uuid>,
    candidate: Option<Candidate>,
    allow_temporary: bool,
}

struct Candidate {
    grant: Grant,
    key: ApiKey,
    target: Option<Uuid>,
}

impl State {
    fn current<'a>(&'a self, root: &'a Root) -> Option<&'a Grant> {
        self.temporary.as_ref().map(|c| &c.grant).or(root.sakura())
    }

    fn reconcile(&mut self, root: &Root) {
        let generation = root.sakura().map(|g| g.generation);
        if self
            .temporary
            .as_ref()
            .is_some_and(|c| c.target != generation)
        {
            self.temporary = None;
        }
        let target = self.current(root).map(|g| g.generation);
        if self
            .attempt
            .as_ref()
            .is_some_and(|a| a.target != target || a.created.elapsed() >= Duration::from_secs(300))
        {
            self.attempt = None;
        }
    }

    fn check_prompt(&mut self, id: AttemptId) -> Result<()> {
        if self.pending(id)?.candidate.is_some() {
            return Err(Failure::Changed);
        }
        Ok(())
    }
    fn pending(&mut self, id: AttemptId) -> Result<&mut Attempt> {
        self.attempt
            .as_mut()
            .filter(|a| a.id == id)
            .ok_or(Failure::Changed)
    }

    fn verify(&self, root: &Root, id: ConnectionId) -> Result<Grant> {
        self.current(root)
            .filter(|g| g.generation == id.0)
            .cloned()
            .ok_or(Failure::Changed)
    }
}

impl<S: CredentialStore> AccountService<S> {
    fn with_grants<T>(
        &self,
        apply: impl FnOnce(&mut State, &mut Transaction<'_>) -> Result<T>,
    ) -> Result<T> {
        let mut tx = self.file.lock()?;
        let mut state = self.external.lock().map_err(|_| Failure::Unavailable)?;
        state.reconcile(tx.current());
        apply(&mut state, &mut tx)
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
        match command {
            Command::Begin(Provider::Shimu) => Err(Failure::Unregistered),
            Command::Submit(id, secret) => self.submit_key(id, secret, network, cancel).await,
            Command::Check(id) => self.check_sakura(id, network, cancel).await,
            other => self.with_grants(|state, tx| self.local(other, state, tx, cancel)),
        }
    }

    fn local(
        &self,
        command: Command,
        state: &mut State,
        tx: &mut Transaction<'_>,
        cancel: &Cancellation,
    ) -> Result<(Outcome, bool)> {
        match command {
            Command::List => {
                let sakura = self.summary(state, tx.current());
                Ok((
                    Outcome::Connections([sakura, Connection::empty(Provider::Shimu)]),
                    false,
                ))
            }
            Command::Begin(Provider::SakuraFrp) => {
                let id = AttemptId(Uuid::new_v4());
                state.attempt = Some(Attempt {
                    id,
                    created: Instant::now(),
                    target: state.current(tx.current()).map(|g| g.generation),
                    candidate: None,
                    allow_temporary: false,
                });
                Ok((Outcome::Key(id), false))
            }
            Command::Cancel(id) => {
                state.attempt = state.attempt.take().filter(|a| a.id != id);
                Ok((Outcome::Cancelled, false))
            }
            Command::Temporary(id) => self.use_once(id, state, cancel),
            Command::Confirm(id) => self.confirm(state, tx, id, cancel),
            Command::Disconnect(id) => self.disconnect(id, state, tx, cancel),
            _ => Err(Failure::Changed),
        }
    }

    async fn submit_key(
        &self,
        id: AttemptId,
        secret: String,
        network: &impl AuthNetwork,
        cancel: &Cancellation,
    ) -> Result<(Outcome, bool)> {
        self.with_grants(|state, _| state.check_prompt(id))?;
        let key = valid_key(&secret)?;
        let info = tokio::select! {
            ()=cancel.cancelled()=>return Ok((Outcome::Cancelled,false)),
            result=profile(network,&key)=>result?,
        };
        if !cancel.is_pending() {
            return Ok((Outcome::Cancelled, false));
        }
        self.with_grants(|state, tx| {
            let replacing = state
                .current(tx.current())
                .is_some_and(|g| g.user_id != info.id.to_string());
            state.check_prompt(id)?;
            let attempt = state.pending(id)?;
            let restricted = info.ban.is_some();
            let grant = Grant {
                user_id: info.id.to_string(),
                name: info.name.clone(),
                expires: None,
                restricted,
                credential: CredentialRef::new(),
                generation: Uuid::new_v4(),
            };
            let target = tx.current().sakura().map(|g| g.generation);
            attempt.candidate = Some(Candidate { grant, key, target });
            Ok((
                Outcome::Review {
                    attempt: id,
                    name: info.name,
                    replacing,
                    restricted,
                },
                false,
            ))
        })
    }
    fn disconnect(
        &self,
        id: ConnectionId,
        state: &mut State,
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
            root.set_sakura(None);
            Ok(())
        })?;
        Ok(finished(true, self.cleanup_grants(tx)))
    }
    fn use_once(
        &self,
        id: AttemptId,
        state: &mut State,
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
    fn summary(&self, state: &State, root: &Root) -> Connection {
        let Some(grant) = state.current(root) else {
            return Connection::empty(Provider::SakuraFrp);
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
            provider: Provider::SakuraFrp,
            name: Some(grant.name.clone()),
            id: Some(ConnectionId(grant.generation)),
            status,
            temporary,
        }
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
        state: &mut State,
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
            tracing::warn!(%error, "Could not persist the SakuraFrp connection");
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
            root.set_sakura(Some(candidate.grant.clone()));
            root.activate(key);

            Ok(())
        })?;
        state.temporary = None;
        state.attempt = None;
        Ok(finished(true, self.cleanup_grants(tx)))
    }

    fn cleanup_grants(&self, tx: &mut Transaction<'_>) -> bool {
        tx.cleanup_retired(None, |key| self.store.remove(&key.name()).is_ok())
            .is_err()
            || tx.current().has_retired()
    }

    async fn check_sakura(
        &self,
        id: ConnectionId,
        network: &impl AuthNetwork,
        cancel: &Cancellation,
    ) -> Result<(Outcome, bool)> {
        let key = self.with_grants(|state, tx| {
            let grant = state.verify(tx.current(), id)?;
            match &state.temporary {
                Some(candidate) => Ok(candidate.key.clone()),
                None => self.stored_key(&grant),
            }
        })?;
        let response = tokio::select! {
            ()=cancel.cancelled()=>return Ok((Outcome::Cancelled,false)),
            result=profile(network,&key)=>result,
        };
        self.with_grants(|state, tx| update_checked(state, tx, id, response, cancel))
    }
}
fn update_checked(
    state: &mut State,
    tx: &mut Transaction<'_>,
    id: ConnectionId,
    response: Result<UserInfo>,
    cancel: &Cancellation,
) -> Result<(Outcome, bool)> {
    let mut grant = state.verify(tx.current(), id)?;
    let original = grant.clone();
    match response {
        Ok(info) if info.id.to_string() == grant.user_id => {
            grant.name = info.name;
            grant.restricted = info.ban.is_some();
            grant.expires = None;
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
        root.set_sakura(Some(grant));
        Ok(())
    })?;
    Ok(finished(true, false))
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
