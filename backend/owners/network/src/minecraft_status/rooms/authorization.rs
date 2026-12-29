// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    DnsResolution, DohConfig, DohResolver, GameStatus, LIMIT, ProbeFailure, bounded, certificate,
    client, decode, form, resolve, valid_hostname,
};
use std::net::SocketAddr;
use tokio::time::timeout;

/// Scheme prefix for the room authorization URL.
const AUTHORIZE_SCHEME: &str = "https://";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    Untrusted,
    Unreachable,
    Manual,
    Rejected,
}

pub struct SakuraGuest {
    host: String,
    addr: SocketAddr,
}

impl SakuraGuest {
    pub async fn status(&self) -> Option<GameStatus> {
        ping(&self.host, self.addr).await
    }
}

enum SakuraHost {
    Verified,
    Manual,
}

fn sakura_host(host: &str) -> Option<SakuraHost> {
    // Verified via authenticated GET https://api.natfrp.com/v4/nodes on 2026-12-24 UTC.
    const VERIFIED: &[&str] = &[
        "act", "aim", "air", "any", "art", "bar", "box", "boy", "bus", "can", "cat", "cup", "dad",
        "end", "few", "fly", "fun", "gap", "hat", "net", "oak", "off", "oil", "put", "rib", "sea",
        "six", "ski", "tip", "top", "use", "way",
    ];
    if host.ends_with(".natfrp.io") && valid_hostname(host) {
        return Some(SakuraHost::Verified);
    }
    let label = host.strip_prefix("frp-")?.strip_suffix(".com")?;
    if VERIFIED.contains(&label) {
        return Some(SakuraHost::Verified);
    }
    (label.len() == 3 && label.bytes().all(|b| b.is_ascii_lowercase()))
        .then_some(SakuraHost::Manual)
}

pub async fn guest(
    host: &str,
    port: u16,
    password: Option<&str>,
    pin: Option<[u8; 32]>,
    dns: DnsResolution,
) -> Result<SakuraGuest, Gate> {
    let node = sakura_host(host).ok_or(Gate::Untrusted)?;
    let resolver =
        DohResolver::new(DohConfig::for_resolution(dns)).map_err(|_| Gate::Unreachable)?;
    let addresses = resolve(&resolver, host, port)
        .await
        .map_err(|error| match error {
            ProbeFailure::NonPublic | ProbeFailure::Invalid => Gate::Untrusted,
            _ => Gate::Unreachable,
        })?;
    let addr = addresses.into_iter().next().ok_or(Gate::Unreachable)?;
    let session = SakuraGuest {
        host: host.to_owned(),
        addr,
    };
    if session.status().await.is_some() {
        return Ok(session);
    }
    let (SakuraHost::Verified, Some(password)) = (node, password) else {
        return Err(Gate::Manual);
    };
    authorize(host, addr, password, pin).await?;
    Ok(session)
}

async fn authorize(
    host: &str,
    addr: SocketAddr,
    password: &str,
    pin: Option<[u8; 32]>,
) -> Result<GameStatus, Gate> {
    let url = format!("{AUTHORIZE_SCHEME}{host}:{}/", addr.port());
    let mut builder = client(host, &[addr])
        .map_err(|_| Gate::Unreachable)?
        .https_only(true);
    if let Some(pin) = pin {
        let config = certificate::pinned_tls(pin).map_err(|_| Gate::Manual)?;
        builder = builder.tls_backend_preconfigured(config);
    }
    let http = builder.build().map_err(|_| Gate::Unreachable)?;
    let response = http.get(&url).send().await.map_err(|_| Gate::Manual)?;
    let page = bounded(response, 256 * 1024).await.ok_or(Gate::Manual)?;
    let body = form::authorization(&page, password).ok_or(Gate::Manual)?;
    let reply = http
        .post(&url)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .map_err(|_| Gate::Unreachable)?;
    match reply.status().as_u16() {
        401 | 403 => return Err(Gate::Rejected),
        200 => {
            let notice = bounded(reply, 256 * 1024).await.ok_or(Gate::Manual)?;
            if form::rejected(&notice) {
                return Err(Gate::Rejected);
            }
        }
        // A redirect may follow authorization. Only the game handshake confirms access.
        302 | 303 => {}
        _ => return Err(Gate::Manual),
    }
    ping(host, addr).await.ok_or(Gate::Unreachable)
}

async fn ping(host: &str, addr: SocketAddr) -> Option<GameStatus> {
    let data = timeout(LIMIT, super::super::request(host, addr.port(), Some(addr)))
        .await
        .ok()?
        .ok()?;
    decode(&data)
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/owners/network/src/minecraft_status/rooms/authorization.rs"]
mod tests;
