// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Coordinates the account document with the system credential store.

use crate::model::Persistence;
use axlauncher_spi::credentials::CredentialStore;

use super::{
    AccountError, AccountId, AccountKey, AccountService, Cached, CredentialRef, McAccount,
    MicrosoftError, SignInCommit, yggdrasil,
};

impl<S: CredentialStore> AccountService<S> {
    pub(super) fn persist(
        &self,
        mut account: McAccount,
        expected: Option<(AccountKey, u64)>,
        secret: &str,
        commit: &SignInCommit,
    ) -> Result<(AccountKey, Option<CredentialRef>, u64, bool, bool), AccountError> {
        let mut tx = self.file.lock()?;
        if !commit.is_pending() {
            return Err(AccountError::Cancelled);
        }
        let mut old = None;
        if let Some((key, generation)) = expected {
            let previous = tx.root.find(key)?;
            if previous.generation != generation {
                return Err(AccountError::SelectionChanged);
            }
            account.record_id = key.record();
            account.generation = generation;
            account.wardrobe = previous.wardrobe.clone();
            account.extra = previous.extra.clone();
            old = previous.credential;
        } else if tx
            .root
            .minecraft
            .accounts
            .iter()
            .any(|a| a.id == account.id)
        {
            return Err(AccountError::Existing);
        }
        let key = account.key();
        let changed = tx.root.selected() != Some(key);
        let fresh = CredentialRef::new();
        tx.update(|root| {
            root.retire([fresh]);
            Ok(())
        })?;
        let persisted = fresh.save(&self.store, secret).is_ok();
        if !commit.begin_commit() {
            tx.cleanup_retired(Some(fresh), |key| self.store.remove(&key.name()).is_ok())?;
            return Err(AccountError::Cancelled);
        }
        account.credential = if persisted { Some(fresh) } else { old };
        if persisted && expected.is_some() {
            account.generation = account
                .generation
                .checked_add(1)
                .ok_or(AccountError::InvalidHierarchy)?
        }
        let result = (
            key,
            account.credential,
            account.generation,
            persisted,
            changed,
        );
        tx.update(|root| {
            if persisted {
                root.activate(fresh);
                root.retire(old);
            }
            root.minecraft.accounts.retain(|a| a.key() != key);
            root.minecraft.accounts.push(account);
            root.minecraft.selected = Some(key.record());
            Ok(())
        })?;
        Ok(result)
    }

    pub(super) fn check_generation(
        &self,
        key: AccountKey,
        generation: u64,
    ) -> Result<(), AccountError> {
        if self.generation(key)? != generation {
            return Err(AccountError::SelectionChanged);
        }
        Ok(())
    }

    pub(super) fn rotate(
        &self,
        key: AccountKey,
        previous: CredentialRef,
        cached: &mut Cached,
        secret: &str,
    ) -> Result<(), AccountError> {
        let mut tx = self.file.lock()?;
        let current = tx.root.find(key)?;
        if current.credential != Some(previous) || current.generation != cached.generation {
            return Err(AccountError::SelectionChanged);
        }
        let fresh = CredentialRef::new();
        tx.update(|root| {
            root.retire([fresh]);
            Ok(())
        })?;
        if fresh.save(&self.store, secret).is_err() {
            cached.session_only = true;
            return Ok(());
        }
        let generation = tx.update(|root| {
            root.activate(fresh);
            root.retire([previous]);
            let account = root
                .minecraft
                .accounts
                .iter_mut()
                .find(|a| a.key() == key)
                .ok_or(AccountError::Missing)?;
            account.generation = account
                .generation
                .checked_add(1)
                .ok_or(AccountError::InvalidHierarchy)?;
            account.credential = Some(fresh);
            Ok(account.generation)
        })?;
        cached.generation = generation;
        cached.credential = Some(fresh);
        cached.session_only = false;
        tx.cleanup_retired(Some(previous), |k| self.store.remove(&k.name()).is_ok())?;
        Ok(())
    }

    pub(super) fn cleanup_retired(
        &self,
        target: Option<CredentialRef>,
    ) -> Result<bool, AccountError> {
        self.file
            .lock()?
            .cleanup_retired(target, |key| self.store.remove(&key.name()).is_ok())
    }

    pub(super) fn persistence(&self, account: &McAccount, cached: Option<&Cached>) -> Persistence {
        if cached.is_some_and(|entry| {
            entry.third_party_sign_in_required
                || matches!(entry.failure, Some((_, MicrosoftError::SignInAgain)))
        }) {
            return Persistence::SignInRequired;
        }
        if cached.is_some_and(|entry| entry.session_only) {
            return Persistence::SessionOnly;
        }
        let Some(key) = account.credential else {
            return Persistence::SignInRequired;
        };
        match self.store.read(&key.name()) {
            Ok(Some(secret)) if usable_credential(account.id, &secret) => Persistence::Saved,
            Ok(_) => Persistence::SignInRequired,
            Err(_) => Persistence::StoreUnavailable,
        }
    }
}

fn usable_credential(id: AccountId, secret: &str) -> bool {
    match id {
        AccountId::Yggdrasil { .. } => {
            serde_json::from_str::<yggdrasil::Tokens>(secret).is_ok_and(|tokens| tokens.is_usable())
        }
        _ => !secret.is_empty(),
    }
}
