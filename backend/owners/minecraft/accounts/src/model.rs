// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Account view data and private account requests, without credential-store references.

use axlauncher_network_spi::ServiceHost;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use axlauncher_spi::Cancellation as SignInCommit;

pub use crate::wardrobe::{Cape, SavedSkin, SkinEdit, Wardrobe};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "uuid", rename_all = "snake_case")]
pub enum AccountId {
    Offline(Uuid),
    Microsoft(Uuid),
    Yggdrasil { profile: Uuid, server: Uuid },
}

impl AccountId {
    pub fn uuid(self) -> Uuid {
        match self {
            Self::Offline(uuid) | Self::Microsoft(uuid) | Self::Yggdrasil { profile: uuid, .. } => {
                uuid
            }
        }
    }

    pub fn is_online(self) -> bool {
        !matches!(self, Self::Offline(_))
    }
}

/// A stable local record plus the provider-qualified identity passed to Minecraft.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AccountKey {
    record: Uuid,
    id: AccountId,
}
impl AccountKey {
    pub fn new(record: Uuid, id: AccountId) -> Self {
        Self { record, id }
    }
    pub fn record(self) -> Uuid {
        self.record
    }
    pub fn id(self) -> AccountId {
        self.id
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    url: String,
    name: String,
}

impl Server {
    pub fn new(url: String, name: String) -> Self {
        Self { url, name }
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}

#[derive(PartialEq, Eq)]
pub struct Account {
    key: AccountKey,
    name: String,
    server: Option<Server>,
    persistence: Option<Persistence>,
}

impl Account {
    pub fn new(
        key: AccountKey,
        name: String,
        server: Option<Server>,
        persistence: Option<Persistence>,
    ) -> Self {
        Self {
            key,
            name,
            server,
            persistence,
        }
    }

    pub fn key(&self) -> AccountKey {
        self.key
    }
    pub fn id(&self) -> AccountId {
        self.key.id()
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn server(&self) -> Option<&Server> {
        self.server.as_ref()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Persistence {
    Saved,
    SessionOnly,
    SignInRequired,
    StoreUnavailable,
}

#[derive(PartialEq, Eq)]
pub struct AccountSnapshot {
    revision: u64,
    wardrobe: Wardrobe,
    accounts: Vec<Account>,
    selected: Option<AccountKey>,
}
impl AccountSnapshot {
    pub fn new(revision: u64, accounts: Vec<Account>, selected: Option<AccountKey>) -> Self {
        Self {
            revision,
            accounts,
            selected,
            wardrobe: Wardrobe::default(),
        }
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn with_wardrobe(mut self, wardrobe: Wardrobe) -> Self {
        self.wardrobe = wardrobe;
        self
    }

    pub fn saved_skins(&self) -> &[SavedSkin] {
        &self.wardrobe.saved
    }

    pub fn offline_skin(&self) -> Option<&SavedSkin> {
        self.wardrobe.offline.as_ref()
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &Account> {
        self.accounts.iter()
    }

    pub fn selected(&self) -> Option<&Account> {
        let selected = self.selected?;
        self.accounts
            .iter()
            .find(|account| account.key() == selected)
    }

    pub fn selected_key(&self) -> Option<AccountKey> {
        self.selected
    }

    pub fn persistence(&self, key: AccountKey) -> Option<Persistence> {
        self.accounts
            .iter()
            .find(|account| account.key() == key)?
            .persistence
    }
}

#[derive(Clone)]
pub struct Profile {
    id: Uuid,
    name: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChoiceId(Uuid);

impl ChoiceId {
    pub fn new(id: Uuid) -> Self {
        Self(id)
    }
}

impl Profile {
    pub fn new(id: Uuid, name: String) -> Self {
        Self { id, name }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Browser,
    Device,
}

pub enum Change {
    Read,
    AddOffline {
        name: String,
        uuid: String,
    },
    Select(Option<AccountKey>),
    Import(std::path::PathBuf),
    Remove(AccountKey),
    Skin {
        key: AccountKey,
        edit: SkinEdit,
        proxy: Option<ServiceHost>,
    },
}

/// A credential-free mutation that the account service committed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommittedChange {
    ConnectionChanged(crate::external::Provider),
    Imported,
    OfflineAdded(AccountKey),
    MinecraftSelected(Option<AccountKey>),
    SignedIn(AccountKey),
    Removed(AccountKey),
    SkinChanged(AccountKey),
}

/// The selection changed by an account commit, without names or credentials.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionChange(pub Option<AccountKey>);

/// A mutation receipt emitted before the service reads the next snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccountCommit {
    change: CommittedChange,
    selection: Option<SelectionChange>,
}

impl AccountCommit {
    pub const fn new(change: CommittedChange, selection: Option<SelectionChange>) -> Self {
        Self { change, selection }
    }

    pub const fn change(self) -> CommittedChange {
        self.change
    }

    pub const fn selection(self) -> Option<SelectionChange> {
        self.selection
    }
}

pub enum Action {
    SakuraRoom,
    External(crate::external::Command),
    Change(Change),
    Microsoft {
        method: Method,
        expected: Option<AccountKey>,
        proxy: Option<ServiceHost>,
    },
    Yggdrasil {
        url: String,
        username: String,
        password: String,
        expected: Option<AccountKey>,
    },
    Choose {
        choice: ChoiceId,
        profile: Profile,
    },
    DiscardChoice(ChoiceId),
    Capes {
        key: AccountKey,
        proxy: Option<ServiceHost>,
    },
    Resolve {
        key: AccountKey,
        proxy: Option<ServiceHost>,
    },
}

pub enum Identity {
    Offline {
        name: String,
        skin: Option<Vec<u8>>,
    },
    Microsoft {
        name: String,
        access_token: String,
        xuid: Option<String>,
    },
    Yggdrasil {
        name: String,
        access_token: String,
        url: String,
        metadata: String,
    },
}

pub enum Reply {
    SakuraRoom(Result<Box<crate::rooms::Access>, crate::rooms::Error>),
    External(crate::external::Outcome),
    Snapshot {
        snapshot: AccountSnapshot,
        notice: Option<String>,
    },
    Committed(AccountCommit),
    Browser {
        url: String,
    },
    Device {
        url: String,
        code: String,
    },
    Profiles {
        choice: ChoiceId,
        profiles: Vec<Profile>,
    },
    Capes(Vec<Cape>),
    Identity(Identity),
    WriteUnchanged,
    Cancelled,
}
