// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Minecraft account identity and a versioned account document.

use std::io;

use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

mod document;
mod imports;
pub mod microsoft;
mod sessions;
pub use crate::model::SignInCommit;
pub mod yggdrasil;
pub use crate::model::AccountId;
use crate::model::{AccountKey, SavedSkin, Wardrobe};
use base64::{Engine as _, engine::general_purpose::STANDARD};
pub use sessions::{AccountService, LaunchIdentity};

fn safe_field(name: &str, value: &Value) -> bool {
    let lower = name.to_ascii_lowercase();
    if [
        "token",
        "pass",
        "secret",
        "key",
        "credential",
        "session",
        "authorization",
    ]
    .iter()
    .any(|s| lower.contains(s))
    {
        return false;
    }
    match value {
        Value::Object(fields) => fields.iter().all(|(k, v)| safe_field(k, v)),
        Value::Array(values) => values.iter().all(|v| safe_field("", v)),
        _ => true,
    }
}

/// A saved Minecraft identity with its local credential reference.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct McAccount {
    record_id: Uuid,
    generation: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wardrobe: Option<crate::model::Wardrobe>,
    id: AccountId,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    credential: Option<CredentialRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    server: Option<crate::model::Server>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

impl McAccount {
    fn at_generation(&self, generation: u64) -> Result<&Self, AccountError> {
        if self.generation != generation {
            return Err(AccountError::SelectionChanged);
        }
        Ok(self)
    }
    fn key(&self) -> AccountKey {
        AccountKey::new(self.record_id, self.id)
    }

    fn reuse_record(&mut self, saved: &Self) {
        self.record_id = saved.record_id;
        self.generation = saved.generation;
        self.credential = saved.credential;
        self.extra.clone_from(&saved.extra);
        if self.wardrobe.is_none() {
            self.wardrobe.clone_from(&saved.wardrobe);
        }
    }

    /// An offline identity with Minecraft's name-based UUID as the default.
    pub fn offline(name: &str, uuid: Option<&str>) -> Result<Self, AccountError> {
        let name = name.trim();
        if !(1..=16).contains(&name.chars().count())
            || !name
                .chars()
                .all(|character| character.is_alphanumeric() || character == '_')
        {
            return Err(AccountError::InvalidName);
        }
        let uuid = match uuid.map(str::trim).filter(|value| !value.is_empty()) {
            Some(uuid) => Uuid::parse_str(uuid).map_err(|_| AccountError::InvalidUuid)?,
            None => offline_uuid(name),
        };
        Ok(Self {
            record_id: Uuid::new_v4(),
            generation: 0,
            wardrobe: None,
            id: AccountId::Offline(uuid),
            name: name.to_owned(),
            credential: None,
            server: None,
            extra: Map::new(),
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn server(&self) -> Option<&crate::model::Server> {
        self.server.as_ref()
    }

    fn has_expected_provider(&self) -> bool {
        match self.id {
            AccountId::Yggdrasil { .. } => self.server().is_some_and(|server| {
                yggdrasil::normalize(server.url()).is_ok()
                    && yggdrasil::account_id(server, self.id.uuid()) == self.id
            }),
            AccountId::Microsoft(_) => self.server.is_none(),
            AccountId::Offline(_) => self.server.is_none() && self.credential.is_none(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct CredentialRef(Uuid);

impl CredentialRef {
    fn new() -> Self {
        Self(Uuid::new_v4())
    }
    fn save(
        self,
        store: &impl axlauncher_spi::credentials::CredentialStore,
        secret: &str,
    ) -> Result<(), AccountError> {
        let key = self.name();
        store
            .write(&key, secret)
            .map_err(|_| AccountError::CredentialStore)?;
        if store
            .read(&key)
            .map_err(|_| AccountError::CredentialStore)?
            .as_deref()
            != Some(secret)
        {
            return Err(AccountError::CredentialStore);
        }
        Ok(())
    }
    fn name(self) -> String {
        format!("v5:{}", self.0)
    }
}

fn offline_uuid(name: &str) -> Uuid {
    let digest = Md5::digest(format!("OfflinePlayer:{name}"));
    uuid::Builder::from_md5_bytes(digest.into()).into_uuid()
}

/// Why an account document or an identity could not be used.
#[derive(Debug, thiserror::Error)]
pub enum AccountError {
    #[error("The selected account changed. Select the account again.")]
    SelectionChanged,
    #[error("Choose a valid 64×64 or 64×32 Minecraft PNG skin.")]
    InvalidSkin,
    #[error("The skin library is full. Remove a saved skin and try again.")]
    SkinLimit,
    #[error("Sign-in was cancelled.")]
    Cancelled,
    #[error("Use 1–16 letters, numbers, or underscores for the player name.")]
    InvalidName,
    #[error("Enter a valid Minecraft UUID.")]
    InvalidUuid,
    #[error("This account is no longer available.")]
    Missing,
    #[error("Close older launchers and add your players again.")]
    Ownership,
    #[error("The account file uses unsupported schema {0}.")]
    UnsupportedSchema(u32),
    #[error("Could not read the account file: {0}")]
    Read(#[source] io::Error),
    #[error("The account file is unreadable.")]
    Decode,
    #[error("The account file contains an invalid Minecraft account provider.")]
    InvalidServer,
    #[error("The account file contains invalid or duplicate account references.")]
    InvalidHierarchy,
    #[error("Could not save the account file: {0}")]
    Write(#[source] io::Error),
    #[error("Could not access the system credential store. Unlock it or sign in again.")]
    CredentialStore,
    #[error(transparent)]
    Microsoft(#[from] microsoft::MicrosoftError),
    #[error(transparent)]
    Yggdrasil(#[from] yggdrasil::YggdrasilError),
}

impl SavedSkin {
    fn decode(&self) -> Result<Vec<u8>, AccountError> {
        if self.png.len() > 32768
            || self.name.is_empty()
            || self.name.len() > 256
            || self.name.chars().any(char::is_control)
        {
            return Err(AccountError::InvalidSkin);
        }
        let bytes = STANDARD
            .decode(&self.png)
            .map_err(|_| AccountError::InvalidSkin)?;
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x40\0\0\0")
            || !matches!(bytes.get(23), Some(64 | 32))
        {
            return Err(AccountError::InvalidSkin);
        }
        Ok(bytes)
    }
}

impl Wardrobe {
    fn repair_import(&mut self) -> bool {
        let count = self.saved.len();
        self.saved.retain(|skin| skin.decode().is_ok());
        self.saved.truncate(256);
        let invalid = self
            .offline
            .as_ref()
            .is_some_and(|skin| skin.decode().is_err());
        if invalid {
            self.offline = None;
        }
        invalid || count != self.saved.len()
    }
}
