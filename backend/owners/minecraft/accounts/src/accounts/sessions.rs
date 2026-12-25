// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Account mutations and the in-memory cache of Minecraft access tokens.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::model::{Account as ViewAccount, AccountSnapshot, SelectionChange};
use axlauncher_network_spi::auth::AuthNetwork;
use axlauncher_spi::credentials::CredentialStore;
use axlauncher_storage::{AccountPaths, DataDir};
use serde_json::Map;
use tokio::sync::Mutex;

use super::document::AccountFile;
use super::microsoft::{self, MicrosoftError, Tokens, VerifiedAccount};
use super::yggdrasil::{self, YggdrasilError};
use super::{AccountError, AccountId, AccountKey, CredentialRef, McAccount, SignInCommit};

mod external;
mod grants;
mod persistence;
mod sakurafrp;
mod shimu;
mod skins;

const REFRESH_RETRY_DELAY: Duration = Duration::from_secs(15);

/// The identity resolved for the next game process.
pub enum LaunchIdentity {
    Microsoft {
        account: McAccount,
        access_token: String,
        xuid: Option<String>,
    },
    Yggdrasil {
        account: McAccount,
        access_token: String,
    },
}

#[derive(Default)]
struct SessionCache {
    accounts: HashMap<AccountKey, Cached>,
}

#[derive(Default)]
struct Cached {
    generation: u64,
    credential: Option<CredentialRef>,
    tokens: Option<Tokens>,
    failure: Option<(Instant, MicrosoftError)>,
    session_only: bool,
    third_party: Option<(Instant, yggdrasil::Tokens)>,
    third_party_sign_in_required: bool,
}

impl Cached {
    fn matches(&self, account: &McAccount) -> bool {
        self.generation == account.generation && self.credential == account.credential
    }
}
/// Manages the current user's player records and serializes credential changes with launch refreshes.
pub struct AccountService<S> {
    file: AccountFile,
    external: std::sync::Mutex<grants::State>,
    notice: std::sync::Mutex<Option<String>>,
    store: S,
    sessions: Mutex<SessionCache>,
}

impl<S: CredentialStore> AccountService<S> {
    pub fn new(data: DataDir, store: S) -> Result<Self, AccountError> {
        let file = AccountFile {
            paths: AccountPaths::for_data(&data).map_err(AccountError::Read)?,
        };
        let notice = file.upgrade(&store)?;
        Ok(Self {
            file,
            external: std::sync::Mutex::default(),
            store,
            sessions: Mutex::default(),
            notice: std::sync::Mutex::new(notice),
        })
    }

    pub fn notice(&self) -> Option<String> {
        self.notice.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    pub fn import(&self, path: &std::path::Path) -> Result<bool, AccountError> {
        let (changed, notice) = self.file.import(path, &self.store)?;
        if let Some(message) = notice {
            *self.notice.lock().unwrap_or_else(|e| e.into_inner()) = Some(message);
        }
        Ok(changed)
    }

    pub async fn snapshot(&self) -> Result<AccountSnapshot, AccountError> {
        let sessions = self.sessions.lock().await;
        let mut root = self.file.read()?;
        if root.has_retired() {
            self.cleanup_retired(None)?;
            root = self.file.read()?;
        }
        let accounts = root
            .players()
            .iter()
            .map(|account| {
                let key = account.key();
                let cached = sessions
                    .accounts
                    .get(&key)
                    .filter(|entry| entry.matches(account));
                let status = account
                    .id
                    .is_online()
                    .then(|| self.persistence(account, cached));
                ViewAccount::new(key, account.name.clone(), account.server.clone(), status)
            })
            .collect();
        let mut snapshot = AccountSnapshot::new(root.revision, accounts, root.selected());
        if let Some(key) = root.selected() {
            snapshot = snapshot.with_wardrobe(root.find(key)?.wardrobe.clone().unwrap_or_default());
        }
        Ok(snapshot)
    }

    #[cfg(test)]
    pub async fn has_volatile_session(&self) -> bool {
        self.sessions
            .lock()
            .await
            .accounts
            .values()
            .any(|cached| cached.session_only)
    }

    pub fn generation(&self, key: AccountKey) -> Result<u64, AccountError> {
        Ok(self.file.read()?.find(key)?.generation)
    }

    pub fn add_offline(
        &self,
        name: &str,
        uuid: Option<&str>,
    ) -> Result<(AccountKey, Option<SelectionChange>), AccountError> {
        let account = McAccount::offline(name, uuid)?;
        self.file.update(|root| {
            let key = root.save_profile(account);
            let selection = root
                .select(Some(key))?
                .then_some(SelectionChange(Some(key)));
            Ok((key, selection))
        })
    }

    pub fn select(&self, key: Option<AccountKey>) -> Result<bool, AccountError> {
        self.file.update(|root| root.select(key))
    }

    /// Removes an account and reports credential cleanup and any deselection.
    pub async fn remove(
        &self,
        key: AccountKey,
    ) -> Result<(bool, Option<SelectionChange>), AccountError> {
        let mut sessions = self.sessions.lock().await;
        let (credential, deselected) = self.file.update(|root| root.remove(key))?;
        sessions.accounts.remove(&key);
        let cleared = credential.is_none() || self.cleanup_retired(credential).unwrap_or(false);
        let selection = deselected.then_some(SelectionChange(None));
        Ok((cleared, selection))
    }

    /// Saves a verified account or replaces the credentials for the expected identity.
    #[cfg(test)]
    pub async fn remember(
        &self,
        verified: VerifiedAccount,
        expected: Option<(AccountKey, u64)>,
    ) -> Result<(), AccountError> {
        self.remember_with_commit(verified, expected, &SignInCommit::default())
            .await
            .map(|_| ())
    }

    pub async fn remember_with_commit(
        &self,
        verified: VerifiedAccount,
        expected: Option<(AccountKey, u64)>,
        commit: &SignInCommit,
    ) -> Result<(AccountKey, Option<SelectionChange>), AccountError> {
        let id = AccountId::Microsoft(verified.profile.id);
        if expected.is_some_and(|(key, _)| id != key.id()) {
            return Err(MicrosoftError::WrongAccount.into());
        }
        let secret = verified.session.refresh.clone();
        let account = McAccount {
            record_id: uuid::Uuid::new_v4(),
            generation: 1,
            wardrobe: None,
            id,
            name: verified.profile.name,
            credential: None,
            server: None,
            extra: Map::new(),
        };
        self.save(
            account,
            expected,
            &secret,
            Cached {
                tokens: Some(verified.session),
                ..Cached::default()
            },
            commit,
        )
        .await
    }

    /// Saves a profile and its server-bound access and client tokens in the system credential store.
    #[cfg(test)]
    pub async fn remember_yggdrasil(
        &self,
        verified: yggdrasil::VerifiedAccount,
        expected: Option<(AccountKey, u64)>,
    ) -> Result<(), AccountError> {
        self.remember_yggdrasil_with_commit(verified, expected, &SignInCommit::default())
            .await
            .map(|_| ())
    }

    pub async fn remember_yggdrasil_with_commit(
        &self,
        verified: yggdrasil::VerifiedAccount,
        expected: Option<(AccountKey, u64)>,
        commit: &SignInCommit,
    ) -> Result<(AccountKey, Option<SelectionChange>), AccountError> {
        let id = yggdrasil::account_id(&verified.server, verified.profile.id());
        if expected.is_some_and(|(key, _)| id != key.id()) {
            return Err(YggdrasilError::WrongProfile.into());
        }
        let account = McAccount {
            record_id: uuid::Uuid::new_v4(),
            generation: 1,
            wardrobe: None,
            id,
            name: verified.profile.name().to_owned(),
            credential: None,
            server: Some(verified.server),
            extra: Map::new(),
        };
        let secret = serde_json::to_string(&verified.tokens).expect("Yggdrasil tokens serialize");
        let cached = Cached {
            third_party: Some((Instant::now(), verified.tokens)),
            ..Cached::default()
        };
        self.save(account, expected, &secret, cached, commit).await
    }

    async fn save(
        &self,
        account: McAccount,
        expected: Option<(AccountKey, u64)>,
        secret: &str,
        mut cached: Cached,
        commit: &SignInCommit,
    ) -> Result<(AccountKey, Option<SelectionChange>), AccountError> {
        let mut sessions = self.sessions.lock().await;

        let (key, credential, generation, persisted, changed) =
            self.persist(account, expected, secret, commit)?;
        cached.credential = credential;
        cached.generation = generation;
        cached.session_only = !persisted;
        sessions.accounts.insert(key, cached);
        let selection = changed.then_some(SelectionChange(Some(key)));
        Ok((key, selection))
    }

    /// Resolves a saved online player and refreshes credentials when needed.
    pub async fn resolve(
        &self,
        key: AccountKey,
        network: &impl AuthNetwork,
    ) -> Result<LaunchIdentity, AccountError> {
        if !key.id().is_online() {
            return Err(AccountError::Missing);
        }
        let mut sessions = self.sessions.lock().await;
        let _refresh = self
            .file
            .paths
            .lock_refresh(key.record())
            .map_err(AccountError::Write)?;
        let account = self.file.read()?.find(key)?.clone();
        let cached = sessions.accounts.entry(key).or_default();
        if cached.credential != account.credential || cached.generation != account.generation {
            *cached = Cached {
                credential: account.credential,
                generation: account.generation,
                ..Cached::default()
            };
        }
        if matches!(key.id(), AccountId::Yggdrasil { .. }) {
            let access_token = self.yggdrasil_token(network, key, &account, cached).await?;
            self.check_generation(key, cached.generation)?;
            return Ok(LaunchIdentity::Yggdrasil {
                account,
                access_token,
            });
        }
        self.access_token(network, key, cached).await?;
        self.check_generation(key, cached.generation)?;
        let tokens = cached.tokens.as_ref().ok_or(AccountError::Missing)?;
        Ok(LaunchIdentity::Microsoft {
            account,
            access_token: tokens.access.clone(),
            xuid: tokens.xuid.clone(),
        })
    }

    async fn yggdrasil_token(
        &self,
        network: &impl AuthNetwork,
        key: AccountKey,
        account: &McAccount,
        cached: &mut Cached,
    ) -> Result<String, AccountError> {
        let server = account
            .server()
            .filter(|server| yggdrasil::account_id(server, account.id.uuid()) == account.id)
            .ok_or(YggdrasilError::InvalidResponse)?;
        if cached.third_party_sign_in_required {
            return Err(YggdrasilError::SignInAgain.into());
        }
        if let Some((checked, tokens)) = &cached.third_party
            && checked.elapsed() < yggdrasil::SESSION_TTL
        {
            return Ok(tokens.access_token.clone());
        }
        let tokens = self
            .read_yggdrasil(cached)
            .inspect_err(|error| mark_yggdrasil_failure(cached, error))?;
        let updated = yggdrasil::validate(network, server, &tokens, account.id.uuid())
            .await
            .map_err(AccountError::from)
            .inspect_err(|error| mark_yggdrasil_failure(cached, error))?;
        if let Some(credential) = cached.credential
            && (cached.session_only || updated.access_token != tokens.access_token)
        {
            let secret = serde_json::to_string(&updated).expect("Yggdrasil tokens serialize");
            self.rotate(key, credential, cached, &secret)?;
        }
        let access_token = updated.access_token.clone();
        cached.third_party = Some((Instant::now(), updated));
        Ok(access_token)
    }

    fn read_yggdrasil(&self, cached: &Cached) -> Result<yggdrasil::Tokens, AccountError> {
        if let Some((_, tokens)) = &cached.third_party {
            return Ok(tokens.clone());
        }
        let key = cached.credential.ok_or(YggdrasilError::SignInAgain)?;
        let secret = self
            .store
            .read(&key.name())
            .map_err(|_| AccountError::CredentialStore)?;
        secret
            .and_then(|value| serde_json::from_str(&value).ok())
            .ok_or_else(|| YggdrasilError::SignInAgain.into())
    }

    async fn access_token<'a>(
        &self,
        network: &impl AuthNetwork,
        key: AccountKey,
        cached: &'a mut Cached,
    ) -> Result<&'a Tokens, AccountError> {
        if cached.tokens.as_ref().is_some_and(Tokens::is_current) {
            return Ok(cached.tokens.as_ref().expect("current Microsoft tokens"));
        }
        if let Some((time, error)) = &cached.failure
            && (matches!(error, MicrosoftError::SignInAgain)
                || time.elapsed() < REFRESH_RETRY_DELAY)
        {
            return cached.recover(error.clone());
        }
        let refresh = self.refresh_token(cached)?;
        let tokens = match microsoft::refresh(network, &refresh).await {
            Ok(tokens) => tokens,
            Err(error) => {
                cached.failure = Some((Instant::now(), error.clone()));
                return cached.recover(error);
            }
        };
        if let Some(credential) = cached.credential
            && (cached.session_only || tokens.refresh != refresh)
        {
            self.rotate(key, credential, cached, &tokens.refresh)?;
        }
        cached.tokens = Some(tokens);
        cached.failure = None;
        Ok(cached.tokens.as_ref().expect("refreshed Microsoft tokens"))
    }

    fn refresh_token(&self, cached: &mut Cached) -> Result<String, AccountError> {
        if let Some(tokens) = &cached.tokens {
            return Ok(tokens.refresh.clone());
        }
        let token = match cached.credential {
            Some(key) => self
                .store
                .read(&key.name())
                .map_err(|_| AccountError::CredentialStore)?,
            None => None,
        };
        match token.filter(|token| !token.is_empty()) {
            Some(token) => Ok(token),
            None => {
                cached.failure = Some((Instant::now(), MicrosoftError::SignInAgain));
                Err(MicrosoftError::SignInAgain.into())
            }
        }
    }
}

fn mark_yggdrasil_failure(cached: &mut Cached, error: &AccountError) {
    cached.third_party_sign_in_required = matches!(
        error,
        AccountError::Yggdrasil(YggdrasilError::SignInAgain | YggdrasilError::WrongProfile)
    );
}

impl Cached {
    fn recover(&self, error: MicrosoftError) -> Result<&Tokens, AccountError> {
        if !matches!(error, MicrosoftError::SignInAgain)
            && let Some(tokens) = self.tokens.as_ref().filter(|tokens| tokens.is_valid())
        {
            return Ok(tokens);
        }
        Err(error.into())
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/minecraft/accounts/src/accounts/sessions.rs"]
mod tests;
