// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use reqwest::{Client, redirect::Policy};
use serde::Deserialize;
use std::{
    io,
    net::{IpAddr, SocketAddr},
    time::Duration,
};
use tokio::{net::TcpStream, time::timeout};
use url::Url;

const LIMIT: Duration = Duration::from_secs(4);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameStatus {
    pub version: String,
    pub protocol: i32,
    pub players: Option<(u32, u32)>,
}

#[derive(Deserialize)]
struct Version {
    name: String,
    protocol: i32,
}

fn decode(bytes: &[u8]) -> Option<GameStatus> {
    #[derive(Deserialize)]
    struct Reply {
        version: Version,
        description: serde_json::Value,
        players: Option<serde_json::Value>,
    }
    let reply: Reply = serde_json::from_slice(bytes).ok()?;
    let version = reply.version;
    if version.name.trim().is_empty()
        || version.name.len() > 120
        || version.name.chars().any(char::is_control)
        || version.protocol < 0
        || !(reply.description.is_string()
            || reply.description.is_object()
            || reply.description.is_array())
    {
        return None;
    }
    let players = reply.players.and_then(|p| {
        Some((
            p.get("online")?.as_u64()?.try_into().ok()?,
            p.get("max")?.as_u64()?.try_into().ok()?,
        ))
    });
    Some(GameStatus {
        version: version.name,
        protocol: version.protocol,
        players,
    })
}

pub async fn local_game(port: u16) -> Option<GameStatus> {
    decode(&super::status("127.0.0.1", port).await.ok()?)
}

fn public(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v) => {
            let [a, b, c, _] = v.octets();
            !(v.is_private()
                || v.is_loopback()
                || v.is_link_local()
                || v.is_documentation()
                || a == 0
                || a >= 224
                || (a == 100 && (64..=127).contains(&b))
                || (a == 192 && ((b == 0 && c == 0) || (b == 88 && c == 99)))
                || (a == 198 && matches!(b, 18 | 19)))
        }
        IpAddr::V6(v) => {
            let [a, b, ..] = v.segments();
            (0x2000..0x4000).contains(&a)
                && !matches!(a, 0x2002 | 0x3fff)
                && !(a == 0x2001 && (b < 0x200 || b == 0xdb8))
        }
    }
}

async fn resolve(host: &str, port: u16) -> Option<SocketAddr> {
    let mut found = tokio::net::lookup_host((host, port)).await.ok()?;
    let first = found.next()?;
    (public(first.ip()) && found.all(|a| public(a.ip()))).then_some(first)
}

fn client(host: &str, addr: SocketAddr) -> Option<Client> {
    Client::builder()
        .no_proxy()
        .resolve(host, addr)
        .redirect(Policy::none())
        .timeout(LIMIT)
        .build()
        .ok()
}

async fn bounded(mut response: reqwest::Response, limit: usize) -> Option<Vec<u8>> {
    if response.status() != 200 {
        return None;
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > limit {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    Some(bytes)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Gate {
    Untrusted,
    Unreachable,
    Manual,
    Rejected,
}

pub async fn public_game(host: &str, port: u16) -> Option<GameStatus> {
    let addr = timeout(LIMIT, resolve(host, port)).await.ok()??;
    ping(host, addr).await
}

pub async fn guest(host: &str, port: u16, password: Option<&str>) -> Result<GameStatus, Gate> {
    if !host.ends_with(".natfrp.io")
        || !host
            .split('.')
            .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    {
        return Err(Gate::Untrusted);
    }
    let addr = timeout(LIMIT, resolve(host, port))
        .await
        .ok()
        .flatten()
        .ok_or(Gate::Untrusted)?;
    if let Some(status) = ping(host, addr).await {
        return Ok(status);
    }
    let url = format!("https://{host}:{port}/");
    let http = client(host, addr).ok_or(Gate::Unreachable)?;
    let response = http.get(&url).send().await.map_err(|_| Gate::Manual)?;
    let page = bounded(response, 65536).await.ok_or(Gate::Manual)?;
    let html = std::str::from_utf8(&page).map_err(|_| Gate::Manual)?;
    if !gate_page(html) {
        return Err(Gate::Manual);
    }
    let password = password.ok_or(Gate::Manual)?;
    let body = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("pw", password)
        .append_pair("persist_auth", "off")
        .finish();
    let reply = http
        .post(&url)
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .map_err(|_| Gate::Unreachable)?;
    if matches!(reply.status().as_u16(), 401 | 403) {
        return Err(Gate::Rejected);
    }
    if !reply.status().is_success() {
        return Err(Gate::Manual);
    }
    ping(host, addr).await.ok_or(Gate::Unreachable)
}

fn gate_page(html: &str) -> bool {
    html.contains("SakuraFrp")
        && html.contains("<form")
        && html.contains("name=\"pw\"")
        && html.contains("name=\"persist_auth\"")
}

async fn ping(host: &str, addr: SocketAddr) -> Option<GameStatus> {
    let data = timeout(LIMIT, super::request(host, addr.port(), Some(addr)))
        .await
        .ok()?
        .ok()?;
    decode(&data)
}

pub async fn probe(endpoint: &str) -> bool {
    timeout(Duration::from_secs(3), test_node(endpoint))
        .await
        .ok()
        .flatten()
        .is_some()
}

async fn test_node(endpoint: &str) -> Option<()> {
    let url = Url::parse(endpoint).ok()?;
    let host = url.host_str()?;
    let addr = resolve(host, url.port_or_known_default()?).await?;
    if url.scheme() == "tcp" {
        TcpStream::connect(addr).await.ok()?;
        return Some(());
    }
    if url.scheme() != "https" {
        return None;
    }
    let response = client(host, addr)?.get(url).send().await.ok()?;
    let bytes = bounded(response, 8192).await?;
    for line in std::str::from_utf8(&bytes).ok()?.lines().take(8) {
        if candidate(line.trim()).await.is_some() {
            return Some(());
        }
    }
    None
}

async fn candidate(line: &str) -> Option<()> {
    let mut url = Url::parse(line).ok()?;
    if url.scheme() != "wss"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    url.set_scheme("https").ok()?;
    let host = url.host_str()?;
    let addr = resolve(host, url.port_or_known_default()?).await?;
    let response = client(host, addr)?.get(url).send().await.ok()?;
    (!response.status().is_redirection()).then_some(())
}

/// The private helper is always reached directly on this machine.
pub async fn helper(port: u16, route: &str, query: &[(&str, &str)]) -> io::Result<Vec<u8>> {
    let mut url = Url::parse(&format!("http://127.0.0.1:{port}/{route}"))
        .map_err(|_| io::ErrorKind::InvalidInput)?;
    if !query.is_empty() {
        url.query_pairs_mut().extend_pairs(query.iter().copied());
    }
    let client = Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(2))
        .build()
        .map_err(|_| io::ErrorKind::NotConnected)?;
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|_| io::ErrorKind::NotConnected)?;
    bounded(response, 65536)
        .await
        .ok_or(io::ErrorKind::InvalidData.into())
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/network/src/minecraft_status/rooms.rs"]
mod tests;
