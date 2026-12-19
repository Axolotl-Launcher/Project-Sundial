//! Account view data and private account requests, without credential-store references.

use std::{fmt, fmt::Display};

use axlauncher_network_spi::ServiceHost;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use crate::Cancellation as SignInCommit;

pub use crate::wardrobe::{Cape, SavedSkin, SkinEdit, Wardrobe};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LauncherId(Uuid);

impl LauncherId {
    pub fn new(uuid: Uuid) -> Self {
        Self(uuid)
    }
}

impl Display for LauncherId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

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

/// A Minecraft identity within one launcher account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AccountKey {
    launcher: LauncherId,
    id: AccountId,
}

impl AccountKey {
    pub fn new(launcher: LauncherId, id: AccountId) -> Self {
        Self { launcher, id }
    }

    pub fn launcher(self) -> LauncherId {
        self.launcher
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

#[derive(PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    id: AccountId,
    name: String,
    server: Option<Server>,
    persistence: Option<Persistence>,
}

impl Account {
    pub fn new(
        id: AccountId,
        name: String,
        server: Option<Server>,
        persistence: Option<Persistence>,
    ) -> Self {
        Self {
            id,
            name,
            server,
            persistence,
        }
    }

    pub fn id(&self) -> AccountId {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn server(&self) -> Option<&Server> {
        self.server.as_ref()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Persistence {
    Saved,
    SessionOnly,
    SignInRequired,
    StoreUnavailable,
}

#[derive(PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountSnapshot {
    other_players: Vec<(AccountKey, String)>,
    wardrobe: Wardrobe,
    launchers: Vec<LauncherAccount>,
    launcher: LauncherId,
    accounts: Vec<Account>,
    selected: Option<AccountId>,
}

impl AccountSnapshot {
    pub fn new(
        launchers: Vec<LauncherAccount>,
        launcher: LauncherId,
        accounts: Vec<Account>,
        selected: Option<AccountId>,
    ) -> Self {
        Self {
            other_players: Vec::new(),
            wardrobe: Wardrobe::default(),
            launchers,
            launcher,
            accounts,
            selected,
        }
    }

    pub fn with_other_players(mut self, players: Vec<(AccountKey, String)>) -> Self {
        self.other_players = players;
        self
    }

    pub fn other_players(&self) -> impl Iterator<Item = (AccountKey, &str)> {
        self.other_players
            .iter()
            .map(|(key, name)| (*key, name.as_str()))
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

    pub fn launchers(&self) -> impl ExactSizeIterator<Item = &LauncherAccount> {
        self.launchers.iter()
    }

    pub fn launcher(&self) -> LauncherId {
        self.launcher
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &Account> {
        self.accounts.iter()
    }

    pub fn selected(&self) -> Option<&Account> {
        let selected = self.selected?;
        self.accounts
            .iter()
            .find(|account| account.id() == selected)
    }

    pub fn selected_key(&self) -> Option<AccountKey> {
        Some(AccountKey::new(self.launcher, self.selected()?.id()))
    }

    pub fn persistence(&self, id: AccountId) -> Option<Persistence> {
        self.accounts
            .iter()
            .find(|account| account.id() == id)?
            .persistence
    }
}

#[derive(PartialEq, Eq, Serialize, Deserialize)]
pub struct LauncherAccount {
    id: LauncherId,
    name: Option<String>,
}

impl LauncherAccount {
    pub fn new(id: LauncherId, name: Option<String>) -> Self {
        Self { id, name }
    }

    pub fn id(&self) -> LauncherId {
        self.id
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Profile {
    id: Uuid,
    name: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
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

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Method {
    Browser,
    Device,
}

#[derive(Serialize, Deserialize)]
pub struct Command {
    roots: crate::path::DataRoots,
    dns: axlauncher_network::DnsResolution,
    action: Action,
}

impl Command {
    pub fn new(data: &axlauncher_storage::DataDir, action: Action) -> Self {
        Self {
            roots: crate::path::DataRoots::capture(data),
            dns: crate::dns_resolution(),
            action,
        }
    }

    pub fn into_parts(
        self,
    ) -> std::io::Result<(
        axlauncher_storage::DataDir,
        axlauncher_network::DnsResolution,
        Action,
    )> {
        Ok((self.roots.rebuild()?, self.dns, self.action))
    }
}

#[derive(Serialize, Deserialize)]
pub enum Change {
    Read,
    CreateLauncher {
        name: String,
    },
    SelectLauncher(LauncherId),
    SwitchPlayer(AccountKey),
    AddOffline {
        launcher: LauncherId,
        name: String,
        uuid: String,
    },
    Select {
        launcher: LauncherId,
        id: Option<AccountId>,
    },
    Remove(AccountKey),
    Skin {
        key: AccountKey,
        edit: SkinEdit,
        proxy: Option<ServiceHost>,
    },
}

/// A credential-free mutation that the account worker committed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommittedChange {
    LauncherCreated(LauncherId),
    LauncherSelected(LauncherId),
    OfflineAdded(AccountKey),
    MinecraftSelected {
        launcher: LauncherId,
        selected: Option<AccountId>,
    },
    SignedIn(AccountKey),
    Removed(AccountKey),
    SkinChanged(AccountKey),
}

/// The selection changed by an account commit, without names or credentials.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SelectionChange {
    Launcher {
        launcher: LauncherId,
        minecraft: Option<AccountId>,
    },
    Minecraft {
        launcher: LauncherId,
        selected: Option<AccountId>,
    },
}

/// A mutation receipt emitted before the worker reads the next snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Serialize, Deserialize)]
pub enum Action {
    Change(Change),
    Microsoft {
        launcher: LauncherId,
        method: Method,
        expected: Option<AccountId>,
        proxy: Option<ServiceHost>,
    },
    Yggdrasil {
        launcher: LauncherId,
        url: String,
        username: String,
        password: String,
        expected: Option<AccountId>,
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

#[derive(Serialize, Deserialize)]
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

#[derive(Serialize, Deserialize)]
pub enum Reply {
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
    Saving,
    WriteUnchanged,
    Cancelled,
}
