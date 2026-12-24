// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use uuid::Uuid;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    SakuraFrp,
    Shimu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Disconnected,
    Connected,
    Restricted,
    Expired,
    CredentialUnavailable,
    Unregistered,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttemptId(pub(crate) Uuid);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConnectionId(pub(crate) Uuid);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connection {
    pub provider: Provider,
    pub name: Option<String>,
    pub id: Option<ConnectionId>,
    pub status: Status,
    pub temporary: bool,
}

impl Connection {
    pub fn empty(provider: Provider) -> Self {
        Self {
            provider,
            name: None,
            id: None,
            temporary: false,
            status: match provider {
                Provider::SakuraFrp => Status::Disconnected,
                Provider::Shimu => Status::Unregistered,
            },
        }
    }
}

pub enum Command {
    List,
    Begin(Provider),
    Submit(AttemptId, String),
    Confirm(AttemptId),
    Temporary(AttemptId),
    Cancel(AttemptId),
    Check(ConnectionId),
    Disconnect(ConnectionId),
}

impl Command {
    pub fn writes(&self) -> bool {
        matches!(
            self,
            Self::Confirm(_) | Self::Check(_) | Self::Disconnect(_)
        )
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Connections([Connection; 2]),
    Key(AttemptId),
    Review {
        attempt: AttemptId,
        name: String,
        replacing: bool,
        restricted: bool,
    },
    OfferTemporary(AttemptId),
    Finished {
        cleanup_pending: bool,
    },
    Cancelled,
    Failed(Failure),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    InvalidKey,
    Unavailable,
    Changed,
    Credential,
    Unregistered,
    Storage,
}
