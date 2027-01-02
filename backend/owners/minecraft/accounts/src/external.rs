// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_storage::protocol;
use std::fmt;
use tokio::sync::mpsc;
use url::Url;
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttemptId(pub(crate) Provider, pub(crate) Uuid);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConnectionId(pub(crate) Provider, pub(crate) Uuid);

impl ConnectionId {
    pub fn provider(self) -> Provider {
        self.0
    }
}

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
            status: Status::Disconnected,
        }
    }
}

pub enum Command {
    List,
    Begin(Provider),
    Wait(AttemptId),
    Submit(AttemptId, String),
    Confirm(AttemptId),
    Temporary(AttemptId),
    Cancel(AttemptId),
    Check(ConnectionId),
    Disconnect(ConnectionId),
}

impl Command {
    pub fn provider(&self) -> Option<Provider> {
        match self {
            Self::List => None,
            Self::Begin(provider) => Some(*provider),
            Self::Wait(id)
            | Self::Submit(id, _)
            | Self::Confirm(id)
            | Self::Temporary(id)
            | Self::Cancel(id) => Some(id.0),
            Self::Check(id) | Self::Disconnect(id) => Some(id.0),
        }
    }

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
    Browser(Authorization),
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
    Denied,
    TimedOut,
    Hosting,
    Cleanup,
    Storage,
}

pub(crate) const REDIRECT: &str = "axolotl://oauth/callback";
pub(crate) type Reply = Result<String, Failure>;

#[derive(Clone)]
pub struct Authorization {
    pub attempt: AttemptId,
    state: Uuid,
    url: Url,
    manual: mpsc::Sender<Reply>,
}

impl fmt::Debug for Authorization {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Authorization([redacted])")
    }
}

impl PartialEq for Authorization {
    fn eq(&self, other: &Self) -> bool {
        self.manual.same_channel(&other.manual)
    }
}
impl Eq for Authorization {}

impl Authorization {
    pub(crate) fn new(attempt: AttemptId, state: Uuid, url: Url) -> (Self, mpsc::Receiver<Reply>) {
        let (manual, receiver) = mpsc::channel(1);
        (
            Self {
                attempt,
                state,
                url,
                manual,
            },
            receiver,
        )
    }

    pub fn url(&self) -> &str {
        self.url.as_str()
    }

    pub fn submit(&self, link: &str) -> bool {
        let Some((state, reply)) = parse(link.trim()) else {
            return false;
        };
        state == self.state && self.manual.try_send(reply).is_ok()
    }
}

pub(crate) fn parse(link: &str) -> Option<(Uuid, Reply)> {
    if link.len() > protocol::MAX_LINK || link.contains('#') || link.chars().any(char::is_control) {
        return None;
    }
    let query = link.strip_prefix(REDIRECT)?.strip_prefix('?')?;
    let mut state = None;
    let mut reply = None;
    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        match key.as_ref() {
            "state" if state.is_none() => {
                state = Some(
                    Uuid::parse_str(&value)
                        .ok()
                        .filter(|uuid| uuid.to_string() == value)?,
                );
            }
            "code"
                if reply.is_none()
                    && !value.is_empty()
                    && value.bytes().all(|b| b.is_ascii_graphic()) =>
            {
                reply = Some(Ok(value.into_owned()))
            }
            "error" if reply.is_none() && !value.is_empty() => reply = Some(Err(Failure::Denied)),
            "state" | "code" | "error" => return None,
            _ => {}
        }
    }
    Some((state?, reply?))
}

pub fn forward_callback(link: &str) -> bool {
    parse(link).is_some_and(|(state, _)| protocol::deliver(state, link).is_ok())
}
