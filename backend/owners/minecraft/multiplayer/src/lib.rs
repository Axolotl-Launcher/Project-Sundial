// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Private Java Edition rooms and provider sessions.
mod invite;
mod nodes;
mod terracotta;
mod world;

use axlauncher_network::minecraft_status::rooms::{self, Gate};
pub use axlauncher_network::minecraft_status::rooms::{
    GameStatus, ProbeFailure, SakuraGuest, local_game,
};
pub use invite::Invite;
pub use nodes::{Node, Probe, Probes};
pub use terracotta::{RoomClient, Terracotta};
pub use world::{Launch, World, Worlds};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Invite,
    Checksum,
    UnknownNode,
    Node,
    Untrusted,
    Manual,
    Password,
    Unreachable,
    Busy,
    Helper,
    Download,
    Platform,
    Version,
    Port,
    Interrupted,
    Timeout,
    Ownership,
    Conflict,
    NoWorld,
    Binding,
    HostOffline,
    Lost,
    GuestProxy,
    HostProxy,
    Closed,
    Protocol,
    Login,
    Quota,
    NoNodes,
    Restrictions,
    Cleanup,
    Storage,
    Client,
}

pub async fn join_sakura(
    invite: &Invite,
    dns: axlauncher_network::DnsResolution,
) -> Result<SakuraGuest, Failure> {
    let Invite::Sakura {
        host,
        port,
        password,
        pin,
    } = invite
    else {
        return Err(Failure::Invite);
    };
    rooms::guest(host, port.get(), password.as_deref(), *pin, dns)
        .await
        .map_err(|gate| match gate {
            Gate::Untrusted => Failure::Untrusted,
            Gate::Unreachable => Failure::Unreachable,
            Gate::Manual => Failure::Manual,
            Gate::Rejected => Failure::Password,
        })
}
