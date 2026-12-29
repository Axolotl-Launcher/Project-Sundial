// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Restricted operations for one temporary SakuraFrp tunnel. No arbitrary URLs or token export.
use crate::external::{ConnectionId, Failure, Provider};
use axlauncher_network::{DnsResolution, auth::AuthHttp, minecraft_status::rooms::valid_hostname};
use axlauncher_network_spi::auth::{ApiKey, AuthNetwork, Body, Request, Response};
use axlauncher_storage::{AccountPaths, rooms::Lease};
use serde::{Deserialize, de::DeserializeOwned};
use std::{collections::BTreeMap, time::Duration};
use uuid::Uuid;

mod host;
mod journal;
pub use host::Forward;
use journal::Intent;

/// Timeout for account room requests.
const REQUEST_TIMEOUT: std::time::Duration = Duration::from_secs(5);
/// Endpoint for room service user information.
const USER_INFO_URL: &str = "https://api.natfrp.com/v4/user/info";
/// Endpoint listing room service nodes.
const NODES_URL: &str = "https://api.natfrp.com/v4/nodes";
/// Endpoint listing room service tunnels.
const TUNNELS_URL: &str = "https://api.natfrp.com/v4/tunnels";
/// Endpoint for deleting a room service tunnel.
const TUNNEL_DELETE_URL: &str = "https://api.natfrp.com/v4/tunnel/delete";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Login,
    Busy,
    Quota,
    NoNodes,
    Restricted,
    Unavailable,
    Storage,
    Cleanup,
    Changed,
    Client,
    Target,
}

#[derive(Deserialize, Clone, Debug, PartialEq, Eq)]
struct Node {
    #[serde(skip)]
    id: u32,
    name: String,
    host: String,
    vip: u32,
    flag: u32,
}
impl Node {
    fn select(mut self, id: &str, level: u32, generation: Uuid) -> Option<Selection> {
        self.id = id.parse().ok()?;
        self.eligible(level).then_some(Selection {
            node: self,
            generation,
        })
    }
    fn required(&self) -> bool {
        self.flag & (1 << 8) != 0
    }
    fn eligible(&self, level: u32) -> bool {
        self.id != 0
            && self.flag & 4 != 0
            && self.flag & ((1 << 9) | (1 << 6)) == 0
            && self.vip <= level
            && valid_hostname(&self.host)
            && !self.name.is_empty()
            && self.name.len() < 160
            && !self.name.chars().any(char::is_control)
    }
}
#[derive(Deserialize)]
struct User {
    id: u64,
    ban: Option<serde::de::IgnoredAny>,
    tunnels: Option<usize>,
    group: Option<Group>,
    traffic: Option<[u64; 2]>,
}
#[derive(Deserialize)]
struct Group {
    level: u32,
}
#[derive(Deserialize)]
struct Tunnel {
    id: u64,
    name: String,
    note: Option<String>,
    node: u32,
    #[serde(rename = "type")]
    kind: String,
    local_ip: Option<String>,
    local_port: Option<u16>,
    remote: Option<String>,
    extra: Option<String>,
    online: bool,
    status: u32,
}

/// Held from the final identity check through child termination and remote reconciliation.
pub struct Access<N = AuthHttp> {
    lease: Lease,
    user: String,
    generation: Uuid,
    key: ApiKey,
    network: N,
}
impl Access {
    pub(crate) fn new(
        lease: Lease,
        user: String,
        generation: Uuid,
        key: ApiKey,
        dns: DnsResolution,
    ) -> Result<Self, Error> {
        let network = AuthHttp::desktop(dns).map_err(|_| Error::Unavailable)?;
        Ok(Self {
            lease,
            user,
            generation,
            key,
            network,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    node: Node,
    generation: Uuid,
}

impl Selection {
    pub fn id(&self) -> u32 {
        self.node.id
    }

    pub fn name(&self) -> &str {
        &self.node.name
    }

    pub fn host(&self) -> &str {
        &self.node.host
    }

    pub fn requires_password(&self) -> bool {
        self.node.required()
    }

    pub fn connection(&self) -> ConnectionId {
        ConnectionId(Provider::SakuraFrp, self.generation)
    }
}

#[derive(Clone)]
pub enum SakuraNode {
    Automatic(ConnectionId),
    Explicit(Selection),
}

pub(crate) fn invalid_key(response: &Response) -> bool {
    match response.status {
        401 => true,
        500 => serde_json::from_slice::<serde_json::Value>(&response.body)
            .is_ok_and(|error| error["code"] == 401),
        _ => false,
    }
}

enum Resource {
    User,
    Nodes,
    Tunnels,
    Create,
    Delete,
}

impl Resource {
    fn url(&self) -> &'static str {
        match self {
            Self::User => USER_INFO_URL,
            Self::Nodes => NODES_URL,
            Self::Tunnels | Self::Create => TUNNELS_URL,
            Self::Delete => TUNNEL_DELETE_URL,
        }
    }
}

impl<N: AuthNetwork> Access<N> {
    async fn send<T: DeserializeOwned>(
        &self,
        resource: Resource,
        body: Option<serde_json::Value>,
        expected: u16,
    ) -> Result<T, Error> {
        let mut request = Request::new(resource.url(), "Axolotl")
            .with_bearer(self.key.expose_secret())
            .with_timeout(REQUEST_TIMEOUT)
            .with_response_limit(1024 * 1024);
        if let Some(body) = body {
            request = request.with_body(Body::Json(body.to_string()))
        }
        let reply = self
            .network
            .send(request)
            .await
            .map_err(|_| Error::Unavailable)?;
        if matches!(resource, Resource::Create) && matches!(reply.status, 400 | 401 | 403 | 422) {
            self.lease.clear().map_err(|_| Error::Storage)?;
        }
        if invalid_key(&reply) {
            return Err(Error::Login);
        }
        if reply.status != expected {
            return Err(Error::Unavailable);
        }
        serde_json::from_slice(&reply.body).map_err(|_| Error::Unavailable)
    }
    async fn identity(&self) -> Result<User, Error> {
        let user: User = self.send(Resource::User, None, 200).await?;
        if user.id.to_string() != self.user {
            return Err(Error::Login);
        }
        if user.ban.is_some() {
            return Err(Error::Restricted);
        }
        Ok(user)
    }
    async fn tunnels(&self) -> Result<Vec<Tunnel>, Error> {
        self.send(Resource::Tunnels, None, 200).await
    }

    pub async fn options(&self) -> Result<Vec<Selection>, Error> {
        if self.pending()?.is_some() {
            return Err(Error::Cleanup);
        }
        let user = self.identity().await?;
        let level = user.group.ok_or(Error::Restricted)?.level;
        if user.traffic.is_none_or(|a| a[1] == 0)
            || self.tunnels().await?.len() >= user.tunnels.ok_or(Error::Quota)?
        {
            return Err(Error::Quota);
        }
        let nodes: BTreeMap<String, Node> = self.send(Resource::Nodes, None, 200).await?;
        let choices = nodes
            .into_iter()
            .filter_map(|(id, node)| node.select(&id, level, self.generation))
            .collect::<Vec<_>>();
        if choices.is_empty() {
            return Err(Error::NoNodes);
        }
        Ok(choices)
    }

    async fn resolve_node(
        &self,
        selection: &SakuraNode,
        protect: bool,
    ) -> Result<Selection, Error> {
        let (connection, explicit) = match selection {
            SakuraNode::Automatic(id) => (*id, None),
            SakuraNode::Explicit(choice) => (choice.connection(), Some(choice)),
        };
        if connection != ConnectionId(Provider::SakuraFrp, self.generation)
            || !protect && explicit.is_some_and(Selection::requires_password)
        {
            return Err(Error::Restricted);
        }
        let mut nodes = self.options().await?.into_iter();
        match explicit {
            Some(selected) => nodes.find(|node| node == selected).ok_or(Error::Changed),
            None => nodes
                .find(|node| protect || !node.requires_password())
                .ok_or(Error::Restricted),
        }
    }

    pub async fn recover(&self) -> Result<(), Error> {
        self.reconcile_tunnel(Recovery::Automatic).await
    }
    pub async fn reconcile_tunnel(&self, mode: Recovery) -> Result<(), Error> {
        let Some(intent) = self.pending()? else {
            return Ok(());
        };
        if intent.user != self.user {
            return Err(Error::Changed);
        }
        self.identity().await?;
        self.remove(intent, mode).await
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Recovery {
    Automatic,
    Retry,
}

pub(crate) fn grant_lease(
    paths: &AccountPaths,
    replacement: Option<&str>,
) -> Result<Lease, Failure> {
    let lease = Lease::sakura(paths).map_err(|_| Failure::Hosting)?;
    let pending = Intent::read(&lease).map_err(|_| Failure::Storage)?;
    if pending.is_some_and(|intent| Some(intent.user.as_str()) != replacement) {
        return Err(Failure::Cleanup);
    }
    Ok(lease)
}
#[cfg(test)]
#[path = "../../../../../tests/backend/owners/minecraft/accounts/src/rooms.rs"]
mod tests;
