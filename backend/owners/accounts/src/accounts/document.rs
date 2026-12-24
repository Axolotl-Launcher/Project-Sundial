// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Serialize only while holding the user store's cross-process lock.
use axlauncher_storage::{AccountPaths, AtomicFile};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::{self, Write},
    path::Path,
};
use uuid::Uuid;

use super::{AccountError, AccountKey, CredentialRef, McAccount};
pub(super) const SCHEMA_VERSION: u32 = 5;

pub(super) struct AccountFile {
    pub(super) paths: AccountPaths,
}

impl AccountFile {
    pub(super) fn read(&self) -> Result<Root, AccountError> {
        Ok(self.lock()?.root)
    }

    pub(super) fn update<T>(
        &self,
        change: impl FnOnce(&mut Root) -> Result<T, AccountError>,
    ) -> Result<T, AccountError> {
        self.lock()?.update(change)
    }

    pub(super) fn lock(&self) -> Result<Transaction<'_>, AccountError> {
        let lock = self.paths.lock().map_err(AccountError::Write)?;
        let root = match fs::read(self.paths.document()) {
            Ok(bytes) => Root::decode(&bytes)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Root::default(),
            Err(e) => return Err(AccountError::Read(e)),
        };
        Ok(Transaction {
            owner: self,
            _lock: lock,
            root,
        })
    }
}

pub(super) struct Transaction<'file> {
    owner: &'file AccountFile,
    _lock: fs::File,
    pub(super) root: Root,
}

impl Transaction<'_> {
    pub(super) fn update<T>(
        &mut self,
        change: impl FnOnce(&mut Root) -> Result<T, AccountError>,
    ) -> Result<T, AccountError> {
        let before = self.root.clone();
        let result = change(&mut self.root)?;
        if before != self.root {
            self.root.publish(&self.owner.paths)?;
        }
        Ok(result)
    }

    pub(super) fn cleanup_retired(
        &mut self,
        target: Option<CredentialRef>,
        mut remove: impl FnMut(CredentialRef) -> bool,
    ) -> Result<bool, AccountError> {
        self.update(|root| {
            let live = root.credentials().collect::<HashSet<_>>();
            root.retired_credentials
                .retain(|key| !live.contains(key) && !remove(*key));
            Ok(target.is_none_or(|key| !root.is_retired(key)))
        })
    }
}

#[derive(Deserialize)]
pub(super) struct Schema {
    pub schema_version: u32,
}

#[derive(Clone, Default, PartialEq, Deserialize, Serialize)]
pub(super) struct Minecraft {
    pub accounts: Vec<McAccount>,
    pub selected: Option<Uuid>,
}

#[derive(Clone, Default, PartialEq, Deserialize, Serialize)]
pub(super) struct Connections {
    pub sakurafrp: Option<Grant>,
    pub shimu: Option<Grant>,
}

#[derive(Clone, PartialEq, Deserialize, Serialize)]
pub(super) struct Grant {
    pub user_id: String,
    pub name: String,
    pub expires: Option<u64>,
    pub restricted: bool,
    pub credential: CredentialRef,
    pub generation: u64,
}

#[derive(Clone, PartialEq, Deserialize, Serialize)]
pub(super) struct Root {
    schema_version: u32,
    pub revision: u64,
    pub minecraft: Minecraft,
    pub external: Connections,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub imports: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    retired_credentials: Vec<CredentialRef>,
}

impl Default for Root {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            revision: 0,
            minecraft: Default::default(),
            external: Default::default(),
            imports: vec![],
            retired_credentials: vec![],
        }
    }
}

impl Root {
    pub(super) fn decode(bytes: &[u8]) -> Result<Self, AccountError> {
        let schema: Schema = serde_json::from_slice(bytes).map_err(|_| AccountError::Decode)?;
        if schema.schema_version != SCHEMA_VERSION {
            return Err(AccountError::UnsupportedSchema(schema.schema_version));
        }
        let root: Self = serde_json::from_slice(bytes).map_err(|_| AccountError::Decode)?;
        root.validate()?;
        Ok(root)
    }

    pub(super) fn credentials(&self) -> impl Iterator<Item = CredentialRef> + '_ {
        self.minecraft
            .accounts
            .iter()
            .filter_map(|a| a.credential)
            .chain(
                [&self.external.sakurafrp, &self.external.shimu]
                    .into_iter()
                    .flatten()
                    .map(|g| g.credential),
            )
    }

    pub(super) fn validate(&self) -> Result<(), AccountError> {
        let mut records = HashSet::new();
        let mut credentials = HashSet::new();
        for account in &self.minecraft.accounts {
            if !account.has_expected_provider() {
                return Err(AccountError::InvalidServer);
            }
            if account.record_id.is_nil()
                || !records.insert(account.record_id)
                || account.name.trim().is_empty()
                || account.name.chars().any(char::is_control)
            {
                return Err(AccountError::InvalidHierarchy);
            }
        }
        if self
            .minecraft
            .selected
            .is_some_and(|id| !records.contains(&id))
            || self.credentials().any(|key| !credentials.insert(key))
        {
            return Err(AccountError::InvalidHierarchy);
        }
        Ok(())
    }

    pub(super) fn publish(&mut self, paths: &AccountPaths) -> Result<(), AccountError> {
        self.validate()?;
        self.revision = self
            .revision
            .checked_add(1)
            .ok_or(AccountError::InvalidHierarchy)?;
        publish(&paths.document(), self)
    }

    pub(super) fn find(&self, key: AccountKey) -> Result<&McAccount, AccountError> {
        self.minecraft
            .accounts
            .iter()
            .find(|a| a.key() == key)
            .ok_or(AccountError::Missing)
    }
    pub(super) fn selected(&self) -> Option<AccountKey> {
        let id = self.minecraft.selected?;
        self.minecraft
            .accounts
            .iter()
            .find(|a| a.record_id == id)
            .map(McAccount::key)
    }
    pub(super) fn selected_mut(&mut self, key: AccountKey) -> Result<&mut McAccount, AccountError> {
        if self.minecraft.selected != Some(key.record()) {
            return Err(AccountError::SelectionChanged);
        }
        self.minecraft
            .accounts
            .iter_mut()
            .find(|a| a.key() == key)
            .ok_or(AccountError::Missing)
    }
    pub(super) fn select(&mut self, key: Option<AccountKey>) -> Result<bool, AccountError> {
        if let Some(k) = key {
            self.find(k)?;
        }
        let changed = self.selected() != key;
        self.minecraft.selected = key.map(AccountKey::record);
        Ok(changed)
    }

    pub(super) fn remove(
        &mut self,
        key: AccountKey,
    ) -> Result<(Option<CredentialRef>, bool), AccountError> {
        let credential = self.find(key)?.credential;
        let selected = self.selected() == Some(key);
        if selected {
            self.minecraft.selected = None;
        }
        self.minecraft
            .accounts
            .retain(|a| a.record_id != key.record());
        self.retire(credential);
        Ok((credential, selected))
    }

    pub(super) fn retire(&mut self, keys: impl IntoIterator<Item = CredentialRef>) {
        self.retired_credentials.extend(keys)
    }
    pub(super) fn activate(&mut self, key: CredentialRef) {
        self.retired_credentials.retain(|k| *k != key)
    }
    pub(super) fn has_retired(&self) -> bool {
        !self.retired_credentials.is_empty()
    }
    pub(super) fn is_retired(&self, key: CredentialRef) -> bool {
        self.retired_credentials.contains(&key)
    }
}

pub(super) fn publish(path: &Path, value: &impl Serialize) -> Result<(), AccountError> {
    let mut file = AtomicFile::new(path).map_err(AccountError::Write)?;
    let encoded = serde_json::to_vec_pretty(value)
        .map_err(io::Error::other)
        .map_err(AccountError::Write)?;
    file.file()
        .write_all(&encoded)
        .map_err(AccountError::Write)?;
    file.commit_durable(path).map_err(AccountError::Write)
}
