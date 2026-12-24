// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Validated destinations and Minecraft Quick Play command line arguments.

#[derive(Clone, PartialEq, Eq)]
pub struct Destination(Target);

#[derive(Clone, PartialEq, Eq)]
enum Target {
    World(String),
    Server(String),
    Room(String),
}

impl Destination {
    pub fn world(folder: &str) -> Option<Self> {
        (axlauncher_domain::is_portable_directory_name(folder) && !folder.starts_with('-'))
            .then(|| Self(Target::World(folder.into())))
    }

    fn multiplayer(address: &str) -> Option<String> {
        let address = address.trim();
        if address.len() > 255 || address.starts_with('-') {
            return None;
        }
        server_endpoint(address)?;
        Some(address.to_owned())
    }

    pub fn server(address: &str) -> Option<Self> {
        Some(Self(Target::Server(Self::multiplayer(address)?)))
    }
    pub fn room(address: &str) -> Option<Self> {
        Some(Self(Target::Room(Self::multiplayer(address)?)))
    }

    pub fn arguments(&self) -> [&str; 2] {
        match &self.0 {
            Target::World(folder) => ["--quickPlaySingleplayer", folder],
            Target::Server(address) | Target::Room(address) => ["--quickPlayMultiplayer", address],
        }
    }

    pub fn address(&self) -> Option<&str> {
        match &self.0 {
            Target::Server(address) => Some(address),
            Target::World(_) | Target::Room(_) => None,
        }
    }

    pub fn folder(&self) -> Option<&str> {
        match &self.0 {
            Target::World(folder) => Some(folder),
            Target::Server(_) | Target::Room(_) => None,
        }
    }
}

pub fn server_endpoint(address: &str) -> Option<(&str, u16)> {
    let (host, port) = match address.strip_prefix('[') {
        Some(rest) => ipv6_endpoint(rest)?,
        None => named_endpoint(address)?,
    };
    let port = port
        .unwrap_or("25565")
        .parse::<std::num::NonZeroU16>()
        .ok()?;
    Some((host, port.get()))
}

fn ipv6_endpoint(rest: &str) -> Option<(&str, Option<&str>)> {
    let (ip, tail) = rest.split_once(']')?;
    ip.parse::<std::net::Ipv6Addr>().ok()?;
    let port = if tail.is_empty() {
        None
    } else {
        Some(tail.strip_prefix(':')?)
    };
    Some((ip, port))
}

fn named_endpoint(address: &str) -> Option<(&str, Option<&str>)> {
    let (host, port) = address
        .split_once(':')
        .map_or((address, None), |(h, p)| (h, Some(p)));
    if host.is_empty()
        || !host
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_'))
    {
        return None;
    }
    Some((host, port))
}

impl std::fmt::Debug for Destination {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.0 {
            Target::World(_) => "World",
            Target::Server(_) => "Server",
            Target::Room(_) => "Temporary room",
        })
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/launch/src/plan/quick_play.rs"]
mod tests;
