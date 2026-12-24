// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{DnsResolution, DohConfig, dns::DohResolver};
use futures::{StreamExt, stream};
use reqwest::{Client, dns::Resolve, redirect::Policy};
use serde::Deserialize;
use std::{
    io,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    num::NonZeroU16,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};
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
    let lookup = tokio::net::lookup_host((host, port));
    let mut found = timeout(LIMIT, lookup).await.ok()?.ok()?;
    let first = found.next()?;
    (public(first.ip()) && found.all(|a| public(a.ip()))).then_some(first)
}

fn client(host: &str, addresses: &[SocketAddr]) -> Option<Client> {
    Client::builder()
        .no_proxy()
        .resolve_to_addrs(host, addresses)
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
    ping(host, resolve(host, port).await?).await
}

pub fn valid_hostname(host: &str) -> bool {
    (3..=247).contains(&host.len())
        && host
            .rsplit_once('.')
            .is_some_and(|(_, tld)| tld.bytes().all(|b| b.is_ascii_alphabetic()))
        && host.split('.').all(valid_id_label)
}

fn valid_id_label(label: &str) -> bool {
    !label.starts_with('-')
        && !label.ends_with('-')
        && (1..=63).contains(&label.len())
        && label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

pub enum SakuraHost {
    Verified,
    Manual,
}

pub fn sakura_host(host: &str) -> Option<SakuraHost> {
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

pub async fn guest(host: &str, port: u16, password: Option<&str>) -> Result<GameStatus, Gate> {
    let node = sakura_host(host).ok_or(Gate::Untrusted)?;
    let addr = resolve(host, port).await.ok_or(Gate::Untrusted)?;
    if let Some(status) = ping(host, addr).await {
        return Ok(status);
    }
    let (SakuraHost::Verified, Some(password)) = (node, password) else {
        return Err(Gate::Manual);
    };
    let url = format!("https://{host}:{port}/");
    let http = client(host, &[addr]).ok_or(Gate::Unreachable)?;
    let response = http.get(&url).send().await.map_err(|_| Gate::Manual)?;
    let page = bounded(response, 65536).await.ok_or(Gate::Manual)?;
    if !std::str::from_utf8(&page).is_ok_and(gate_page) {
        return Err(Gate::Manual);
    }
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
    match reply.status().as_u16() {
        401 | 403 => Err(Gate::Rejected),
        200..=299 => ping(host, addr).await.ok_or(Gate::Unreachable),
        _ => Err(Gate::Manual),
    }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeFailure {
    Dns,
    NonPublic,
    Timeout,
    Connection,
    Http,
    Empty,
    Invalid,
}

/// A batch shares DNS lookups, including nodes listed by the same operator.
pub struct NodeProber(DohResolver);

impl NodeProber {
    pub fn new(dns: DnsResolution) -> Result<Self, ProbeFailure> {
        DohResolver::new(DohConfig::for_resolution(dns))
            .map(Self)
            .map_err(|_| ProbeFailure::Dns)
    }

    pub async fn probe(&self, endpoint: &str) -> Result<(), ProbeFailure> {
        timeout(Duration::from_secs(3), self.check(node_url(endpoint)?))
            .await
            .map_err(|_| ProbeFailure::Timeout)?
    }

    async fn check(&self, url: Url) -> Result<(), ProbeFailure> {
        match url.scheme() {
            "tcp" => connect(self.addresses(&url).await?).await,
            "https" => {
                let response = self.get(url).await?;
                let bytes = bounded(response, 8192).await.ok_or(ProbeFailure::Http)?;
                self.candidates(&bytes).await
            }
            _ => Err(ProbeFailure::Invalid),
        }
    }

    async fn addresses(&self, url: &Url) -> Result<Vec<SocketAddr>, ProbeFailure> {
        let host = url.host_str().ok_or(ProbeFailure::Invalid)?;
        let port = url
            .port_or_known_default()
            .filter(|p| *p != 0)
            .ok_or(ProbeFailure::Invalid)?;
        if let Ok(ip) = host.trim_matches(['[', ']']).parse() {
            return public_nodes([SocketAddr::new(ip, port)], port);
        }
        let name = host.parse().map_err(|_| ProbeFailure::Invalid)?;
        let addresses = self.0.resolve(name).await.map_err(|_| ProbeFailure::Dns)?;
        public_nodes(addresses, port)
    }

    async fn get(&self, url: Url) -> Result<reqwest::Response, ProbeFailure> {
        let addresses = self.addresses(&url).await?;
        let host = url.host_str().ok_or(ProbeFailure::Invalid)?;
        client(host, &addresses)
            .ok_or(ProbeFailure::Connection)?
            .get(url)
            .send()
            .await
            .map_err(|_| ProbeFailure::Connection)
    }

    async fn candidates(&self, bytes: &[u8]) -> Result<(), ProbeFailure> {
        let text = std::str::from_utf8(bytes).map_err(|_| ProbeFailure::Invalid)?;
        let mut failure = ProbeFailure::Empty;
        for line in text
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .take(8)
        {
            match self.candidate(line).await {
                Ok(()) => return Ok(()),
                Err(error) => failure = error,
            }
        }
        Err(failure)
    }

    async fn candidate(&self, line: &str) -> Result<(), ProbeFailure> {
        let mut url = node_url(line)?;
        if url.scheme() != "wss" {
            return Err(ProbeFailure::Invalid);
        }
        url.set_scheme("https").map_err(|_| ProbeFailure::Invalid)?;
        let response = self.get(url).await?;
        if response.status().is_redirection() {
            return Err(ProbeFailure::Http);
        }
        Ok(())
    }
}

fn node_url(raw: &str) -> Result<Url, ProbeFailure> {
    let url = Url::parse(raw).map_err(|_| ProbeFailure::Invalid)?;
    if !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
        return Err(ProbeFailure::Invalid);
    }
    Ok(url)
}

fn public_nodes(
    addresses: impl IntoIterator<Item = SocketAddr>,
    port: u16,
) -> Result<Vec<SocketAddr>, ProbeFailure> {
    let mut targets = Vec::new();
    for mut addr in addresses {
        if !public(addr.ip()) {
            return Err(ProbeFailure::NonPublic);
        }
        addr.set_port(port);
        targets.push(addr);
    }
    if targets.is_empty() {
        return Err(ProbeFailure::Dns);
    }
    Ok(targets)
}

async fn connect(addresses: Vec<SocketAddr>) -> Result<(), ProbeFailure> {
    let reached = stream::iter(addresses)
        .map(TcpStream::connect)
        .buffer_unordered(2)
        .any(|result| std::future::ready(result.is_ok()))
        .await;
    reached.then_some(()).ok_or(ProbeFailure::Connection)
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

/// Read the game port selected by Terracotta after it reports `host-ok`.
pub async fn terracotta_server_port(scaffolding: NonZeroU16) -> io::Result<NonZeroU16> {
    timeout(Duration::from_secs(2), async {
        let mut socket = TcpStream::connect((Ipv4Addr::LOCALHOST, scaffolding.get())).await?;
        socket.write_all(b"\x0dc:server_port\0\0\0\0").await?;
        // The server keeps the stream open. Read one success frame with a two-byte body.
        let mut header = [0; 5];
        socket.read_exact(&mut header).await?;
        if header != [0, 0, 0, 0, 2] {
            return Err(io::ErrorKind::InvalidData.into());
        }
        NonZeroU16::new(socket.read_u16().await?).ok_or(io::ErrorKind::InvalidData.into())
    })
    .await
    .map_err(|_| io::ErrorKind::TimedOut)?
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/network/src/minecraft_status/rooms.rs"]
mod tests;
