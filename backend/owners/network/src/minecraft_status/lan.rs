// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use if_addrs::Interface;
use socket2::{Domain, Socket, Type};
use std::{
    collections::{BTreeMap, HashSet},
    io,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    num::NonZeroU16,
    time::{Duration, Instant},
};
use tokio::net::UdpSocket;

/// Time a LAN server announcement stays valid.
const SEEN_TTL: std::time::Duration = Duration::from_secs(5);

#[derive(Clone, PartialEq, Eq)]
pub struct Announcement {
    pub label: String,
    pub port: NonZeroU16,
}

fn parse(packet: &[u8]) -> Option<Announcement> {
    if packet.len() > 1024 {
        return None;
    }
    let text = std::str::from_utf8(packet).ok()?;
    let (label, port) = text
        .strip_prefix("[MOTD]")?
        .strip_suffix("[/AD]")?
        .split_once("[/MOTD][AD]")?;
    if label.is_empty()
        || label.contains("[/MOTD]")
        || label.contains("[AD]")
        || label.contains("陶瓦联机大厅")
        || !port.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let label = label
        .chars()
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(96)
        .collect::<String>();
    (!label.trim().is_empty()).then_some(Announcement {
        label,
        port: port.parse().ok()?,
    })
}

pub fn network_id() -> Option<u64> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut addresses = if_addrs::get_if_addrs()
        .ok()?
        .into_iter()
        .filter(Interface::is_oper_up)
        .map(|i| i.ip())
        .collect::<Vec<_>>();
    addresses.sort();
    let mut hash = DefaultHasher::new();
    addresses.hash(&mut hash);
    Some(hash.finish())
}

pub struct Discovery {
    v4: Option<UdpSocket>,
    v6: Option<UdpSocket>,
    local: HashSet<IpAddr>,
    seen: BTreeMap<NonZeroU16, (Instant, Announcement)>,
}

impl Discovery {
    pub fn open() -> io::Result<Self> {
        let interfaces = if_addrs::get_if_addrs()?
            .into_iter()
            .filter(Interface::is_oper_up)
            .collect::<Vec<_>>();
        let v4 = bind(&interfaces, false).ok();
        let v6 = bind(&interfaces, true).ok();
        if v4.is_none() && v6.is_none() {
            return Err(io::ErrorKind::AddrNotAvailable.into());
        }
        Ok(Self {
            v4,
            v6,
            local: interfaces.iter().map(Interface::ip).collect(),
            seen: BTreeMap::new(),
        })
    }

    pub async fn scan(&mut self, duration: Duration) -> Vec<Announcement> {
        let mut a = [0; 1025];
        let mut b = [0; 1025];
        let deadline = tokio::time::sleep(duration);
        tokio::pin!(deadline);
        loop {
            tokio::select! {
                biased;
                () = &mut deadline => break,
                packet = receive(&self.v4, &mut a) => self.record(packet, &a),
                packet = receive(&self.v6, &mut b) => self.record(packet, &b),
            }
        }
        self.seen.retain(|_, (seen, _)| seen.elapsed() < SEEN_TTL);
        self.seen.values().map(|(_, a)| a.clone()).collect()
    }

    fn record(&mut self, packet: (usize, SocketAddr), buffer: &[u8]) {
        let (length, source) = packet;
        if !self.local.contains(&source.ip()) || self.seen.len() >= 64 {
            return;
        }
        if let Some(entry) = parse(&buffer[..length]) {
            self.seen.insert(entry.port, (Instant::now(), entry));
        }
    }
}

async fn receive(socket: &Option<UdpSocket>, buf: &mut [u8]) -> (usize, SocketAddr) {
    if let Some(socket) = socket
        && let Ok(packet) = socket.recv_from(buf).await
    {
        return packet;
    }
    std::future::pending().await
}

fn bind(interfaces: &[Interface], v6: bool) -> io::Result<UdpSocket> {
    let domain = if v6 { Domain::IPV6 } else { Domain::IPV4 };
    let socket = Socket::new(domain, Type::DGRAM, None)?;
    socket.set_reuse_address(true)?;
    socket.set_nonblocking(true)?;
    let bind = if v6 {
        socket.set_only_v6(true)?;
        SocketAddr::new(Ipv6Addr::UNSPECIFIED.into(), 4445)
    } else {
        SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(), 4445)
    };
    socket.bind(&bind.into())?;
    let mut joined = false;
    for interface in interfaces {
        joined |= match interface.ip() {
            IpAddr::V4(ip) if !v6 => socket
                .join_multicast_v4(&Ipv4Addr::new(224, 0, 2, 60), &ip)
                .is_ok(),
            IpAddr::V6(_) if v6 => socket
                .join_multicast_v6(
                    &Ipv6Addr::new(0xff75, 0x230, 0, 0, 0, 0, 0, 0x60),
                    interface.index.unwrap_or(0),
                )
                .is_ok(),
            _ => false,
        }
    }
    if !joined {
        return Err(io::ErrorKind::AddrNotAvailable.into());
    }
    UdpSocket::from_std(socket.into())
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/network/src/minecraft_status/lan.rs"]
mod tests;
