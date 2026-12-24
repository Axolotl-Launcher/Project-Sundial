// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! One-way import. Only the installed source can authorize a keyring copy.
use axlauncher_attributes::{compat, compat_scope};
use axlauncher_spi::credentials::CredentialStore;
use axlauncher_storage::AccountSource;
use serde::Deserialize;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fs, io, path::Path};
use uuid::Uuid;

use super::{
    AccountError, AccountId, CredentialRef, McAccount,
    document::{AccountFile, Root, SCHEMA_VERSION, Schema, publish},
};
use crate::model::{Server, Wardrobe};

const REASON: &str = "An older account file was left intact. Import your players from accounts.json or sign in again.";

#[derive(Deserialize)]
struct Group {
    id: Uuid,
    mc_accounts: Vec<Player>,
    selected: Option<AccountId>,
}

#[derive(Deserialize)]
struct Owner {
    launcher_accounts: Vec<Group>,
    selected_launcher: Option<Uuid>,
}

#[derive(Deserialize)]
struct Players {
    accounts: Vec<Player>,
    selected: Option<AccountId>,
}

#[derive(Deserialize, PartialEq)]
struct Player {
    id: AccountId,
    name: String,
    server: Option<Server>,
    wardrobe: Option<Wardrobe>,
    credential: Option<Reference>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

#[compat(
    reason = "Read bare and scoped credential references from accounts schemas 1 through 4",
    remove_when = "Support for imports before accounts schema 5 ends"
)]
#[derive(Deserialize, PartialEq)]
#[serde(untagged)]
enum Reference {
    Bare(Uuid),
    Scoped { key: Uuid },
}

#[compat_scope]
fn players(bytes: &[u8], principal: Option<&str>) -> Result<Players, AccountError> {
    let schema: Schema = serde_json::from_slice(bytes).map_err(|_| AccountError::Decode)?;
    match schema.schema_version {
        #[compat(
            reason = "Import flat player lists from accounts schemas 1 through 3",
            remove_when = "Support for imports before accounts schema 5 ends"
        )]
        1..=3 => serde_json::from_slice(bytes).map_err(|_| AccountError::Decode),
        #[compat(
            reason = "Import the proven current user's groups from accounts schema 4",
            remove_when = "Support for imports before accounts schema 5 ends"
        )]
        4 => {
            #[derive(Deserialize)]
            struct File {
                device_roots: HashMap<String, Value>,
            }
            let mut file: File = serde_json::from_slice(bytes).map_err(|_| AccountError::Decode)?;
            let value = file
                .device_roots
                .remove(principal.ok_or(AccountError::Ownership)?)
                .ok_or(AccountError::Ownership)?;
            let mut owner: Owner =
                serde_json::from_value(value).map_err(|_| AccountError::Decode)?;
            let mut result = Players {
                accounts: vec![],
                selected: None,
            };
            if owner.launcher_accounts.is_empty() && owner.selected_launcher.is_none() {
                return Ok(result);
            }
            let selected = owner
                .launcher_accounts
                .iter()
                .position(|g| Some(g.id) == owner.selected_launcher)
                .ok_or(AccountError::InvalidHierarchy)?;
            let group = owner.launcher_accounts.remove(selected);
            result.selected = group.selected;
            result.accounts = group.mc_accounts;
            if result
                .selected
                .is_some_and(|id| !result.accounts.iter().any(|p| p.id == id))
            {
                return Err(AccountError::InvalidHierarchy);
            }
            for group in owner.launcher_accounts {
                result.accounts.extend(group.mc_accounts)
            }
            Ok(result)
        }
        other => Err(AccountError::UnsupportedSchema(other)),
    }
}

impl AccountFile {
    pub(super) fn upgrade(
        &self,
        store: &impl CredentialStore,
    ) -> Result<Option<String>, AccountError> {
        let _lock = self.paths.lock().map_err(AccountError::Write)?;
        let mut root = match fs::read(self.paths.document()) {
            Ok(bytes) => match Root::decode(&bytes) {
                Ok(root) => Some(root),
                Err(AccountError::UnsupportedSchema(version))
                    if (1..SCHEMA_VERSION).contains(&version) =>
                {
                    self.paths.backup(&bytes).map_err(AccountError::Write)?;
                    let source = self.paths.sources().remove(0);
                    self.recover(&Root::default(), store)?;
                    let mut root = Root::default();
                    self.merge(&mut root, &bytes, source.binding(), true, true, store)?;
                    Some(root)
                }
                Err(error) => return Err(error),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(AccountError::Read(e)),
        };
        let initial = root.is_none();
        let root = root.take().unwrap_or_default();
        self.recover(&root, store)?;
        Ok(self.additional_sources(root, initial, store))
    }

    pub(super) fn import(
        &self,
        path: &Path,
        store: &impl CredentialStore,
    ) -> Result<bool, AccountError> {
        let mut tx = self.lock()?;
        let source = AccountSource::selected(path).map_err(AccountError::Read)?;
        let bytes = source.read().map_err(AccountError::Read)?;
        self.recover(tx.current(), store)?;
        self.merge(
            tx.for_import(),
            &bytes,
            source.binding(),
            false,
            false,
            store,
        )
    }

    fn recover(&self, root: &Root, store: &impl CredentialStore) -> Result<(), AccountError> {
        let path = self.paths.journal();
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(AccountError::Read(e)),
        };
        let staged: Vec<CredentialRef> =
            serde_json::from_slice(&bytes).map_err(|_| AccountError::Decode)?;
        let live = root.credentials().collect::<std::collections::HashSet<_>>();
        for key in staged.into_iter().filter(|key| !live.contains(key)) {
            store
                .remove(&key.name())
                .map_err(|_| AccountError::CredentialStore)?
        }
        fs::remove_file(path).map_err(AccountError::Write)
    }

    pub(super) fn merge(
        &self,
        root: &mut Root,
        bytes: &[u8],
        principal: Option<String>,
        initial: bool,
        trusted: bool,
        store: &impl CredentialStore,
    ) -> Result<bool, AccountError> {
        let digest = receipt(bytes);
        if root.imported(&digest) {
            return Ok(false);
        }
        let list = players(bytes, principal.as_deref())?;
        if list
            .selected
            .is_some_and(|id| !list.accounts.iter().any(|player| player.id == id))
        {
            return Err(AccountError::InvalidHierarchy);
        }
        let mut staged = Vec::new();
        let mut unique = Vec::new();
        for player in list.accounts {
            push_unique(&mut unique, player);
        }
        for player in unique {
            let mut account = player.metadata(trusted)?;
            account.credential = player.copy_credential(
                trusted,
                principal.as_deref(),
                store,
                &mut staged,
                &self.paths.journal(),
            )?;
            let selected = initial && list.selected == Some(account.id);
            player.append(root, account, selected);
        }
        root.finish_import(digest, &self.paths)?;
        self.recover(root, store)?;
        Ok(true)
    }
}

fn receipt(bytes: &[u8]) -> String {
    base64::Engine::encode(
        &base64::engine::general_purpose::URL_SAFE_NO_PAD,
        Sha256::digest(bytes),
    )
}

impl Player {
    fn copy_credential(
        &self,
        trusted: bool,
        principal: Option<&str>,
        store: &impl CredentialStore,
        staged: &mut Vec<CredentialRef>,
        journal: &Path,
    ) -> Result<Option<CredentialRef>, AccountError> {
        if !trusted {
            return Ok(None);
        }
        let name = match (&self.credential, principal) {
            (Some(Reference::Bare(key)), _) => key.to_string(),
            (Some(Reference::Scoped { key }), Some(owner)) => format!("{owner}:{key}"),
            _ => return Ok(None),
        };
        let Some(secret) = store
            .read(&name)
            .map_err(|_| AccountError::CredentialStore)?
            .filter(|s| !s.is_empty())
        else {
            return Ok(None);
        };
        let key = CredentialRef::new();
        staged.push(key);
        publish(journal, staged)?;
        key.save(store, &secret)?;
        Ok(Some(key))
    }
    fn append(&self, root: &mut Root, account: McAccount, selected: bool) {
        let record = if self.credential.is_some() {
            let record = account.record_id;
            root.players_mut().push(account);
            record
        } else {
            merge_player(root, account)
        };
        if selected {
            root.select_import(record);
        }
    }
    fn metadata(&self, trusted: bool) -> Result<McAccount, AccountError> {
        if !self.id.is_online() && self.credential.is_some() {
            return Err(AccountError::InvalidServer);
        }
        if let Some(wardrobe) = &self.wardrobe {
            wardrobe.validate()?;
        }
        let mut extra = self.extra.clone();
        extra.retain(|name, value| {
            trusted
                && !matches!(
                    name.as_str(),
                    "generation" | "record_id" | "schema_version" | "principal" | "device_roots"
                )
                && super::safe_field(name, value)
        });
        Ok(McAccount {
            record_id: Uuid::new_v4(),
            generation: 1,
            id: self.id,
            name: self.name.clone(),
            server: self.server.clone(),
            wardrobe: self.wardrobe.clone(),
            credential: None,
            extra,
        })
    }
}

fn merge_player(root: &mut Root, account: McAccount) -> Uuid {
    for saved in root.players_mut() {
        if saved.id != account.id
            || saved.name != account.name
            || saved.credential.is_some()
            || account.credential.is_some()
            || saved.server != account.server
            || saved.extra != account.extra
        {
            continue;
        }
        let mut union = saved.wardrobe.clone().unwrap_or_default();
        let other = account.wardrobe.clone().unwrap_or_default();
        if union.offline != other.offline
            || other
                .saved
                .iter()
                .any(|skin| union.saved.iter().any(|s| s.name == skin.name && s != skin))
        {
            continue;
        }
        for skin in other.saved {
            push_unique(&mut union.saved, skin);
        }
        if union.saved.len() > 256 {
            continue;
        }
        if !union.saved.is_empty() {
            saved.wardrobe = Some(union)
        }
        return saved.record_id;
    }
    let id = account.record_id;
    root.players_mut().push(account);
    id
}

impl AccountFile {
    fn additional_sources(
        &self,
        mut root: Root,
        mut initial: bool,
        store: &impl CredentialStore,
    ) -> Option<String> {
        let mut notice = None;
        for source in self.paths.sources() {
            let result = self.include_source(&mut root, source, initial, store);
            match result {
                Ok(imported) => initial &= !imported,
                Err(error) => notice = Some(format!("{REASON} {error}")),
            }
        }
        notice
    }
    fn include_source(
        &self,
        root: &mut Root,
        source: AccountSource,
        initial: bool,
        store: &impl CredentialStore,
    ) -> Result<bool, AccountError> {
        if source.path() == self.paths.document() {
            return Ok(false);
        }
        let bytes = match source.read() {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(AccountError::Read(e)),
        };
        if root.imported(&receipt(&bytes)) {
            return Ok(false);
        }
        if !source.is_installed() {
            return Err(AccountError::Ownership);
        }
        self.merge(root, &bytes, source.binding(), initial, true, store)
    }
}

fn push_unique<T: PartialEq>(list: &mut Vec<T>, item: T) {
    if !list.contains(&item) {
        list.push(item)
    }
}
