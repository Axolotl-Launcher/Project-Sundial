// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Portable Home preferences and the destinations accepted by Quick Play.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetKind {
    Calendar,
    Insights,
    Challenge,
    Instances,
    Servers,
}

impl WidgetKind {
    pub const ALL: [Self; 5] = [
        Self::Calendar,
        Self::Insights,
        Self::Challenge,
        Self::Instances,
        Self::Servers,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Widget {
    pub kind: WidgetKind,
    pub wide: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    pub name: String,
    pub address: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub widgets: Vec<Widget>,
    pub servers: BTreeMap<String, Vec<Server>>,
    pub challenge: usize,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            widgets: WidgetKind::ALL
                .map(|kind| Widget { kind, wide: false })
                .to_vec(),
            servers: BTreeMap::new(),
            challenge: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Destination(Target);
#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    World(String),
    Server(String),
}

impl Destination {
    pub fn world(folder: &str) -> Option<Self> {
        (crate::is_portable_directory_name(folder) && !folder.starts_with('-'))
            .then(|| Self(Target::World(folder.into())))
    }
    pub fn server(address: &str) -> Option<Self> {
        let address = address.trim();
        if address.len() > 255 || address.starts_with('-') {
            return None;
        }
        server_endpoint(address)?;
        Some(Self(Target::Server(address.into())))
    }
    pub fn arguments(&self) -> [&str; 2] {
        match &self.0 {
            Target::World(folder) => ["--quickPlaySingleplayer", folder],
            Target::Server(address) => ["--quickPlayMultiplayer", address],
        }
    }
    pub fn address(&self) -> Option<&str> {
        match &self.0 {
            Target::Server(address) => Some(address),
            Target::World(_) => None,
        }
    }
    pub fn folder(&self) -> Option<&str> {
        match &self.0 {
            Target::World(folder) => Some(folder),
            Target::Server(_) => None,
        }
    }
}

pub fn server_endpoint(address: &str) -> Option<(&str, u16)> {
    let (host, port) = if let Some(rest) = address.strip_prefix('[') {
        let (ip, tail) = rest.split_once(']')?;
        ip.parse::<std::net::Ipv6Addr>().ok()?;
        (
            ip,
            if tail.is_empty() {
                None
            } else {
                Some(tail.strip_prefix(':')?)
            },
        )
    } else {
        let (host, port) = address
            .split_once(':')
            .map_or((address, None), |(h, p)| (h, Some(p)));
        if !host
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_'))
        {
            return None;
        }
        (host, port)
    };
    if host.is_empty() {
        return None;
    }
    let port = port
        .unwrap_or("25565")
        .parse::<std::num::NonZeroU16>()
        .ok()?;
    Some((host, port.get()))
}
