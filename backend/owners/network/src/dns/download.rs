// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Address selection for direct connections to the public content CDNs.

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axlauncher_network_spi::FetchError;
use bytes::Bytes;
use futures::{FutureExt, StreamExt, stream::FuturesUnordered};
use reqwest::dns::{Addrs, Name as HttpName, Resolve, Resolving};
use rustls::pki_types::ServerName;
use tokio::sync::{Mutex as AsyncMutex, Semaphore};
use tokio::time::timeout;
use tokio_rustls::TlsConnector;

use super::{Answer, DohResolver, MIN_CACHE_TTL, Name, RecordType, Resolver, system_addresses};
use crate::{download_cap_active, mirrors::content_host};

/// Sampling window for DNS download speed.
const SAMPLE_WINDOW: std::time::Duration = Duration::from_millis(200);
/// Minimum window for DNS download rate.
const RATE_MIN_WINDOW: std::time::Duration = Duration::from_millis(10);
/// Concurrent DNS handshakes allowed.
const HANDSHAKE_CONCURRENCY: usize = 16;

// Don't wait for a stalled provider after another has supplied usable addresses.
const ANSWER_GRACE: Duration = Duration::from_millis(500);
const HANDSHAKE_BUDGET: Duration = Duration::from_millis(1500);
const TRIAL_INTERVAL: Duration = Duration::from_secs(2);
static HANDSHAKES: Semaphore = Semaphore::const_new(HANDSHAKE_CONCURRENCY);

type Slot = Arc<AsyncMutex<Option<Arc<Routes>>>>;

pub(crate) struct FileResolver {
    base: Arc<DohResolver>,
    hosts: Mutex<HashMap<String, Slot>>,
}

impl std::fmt::Debug for FileResolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileResolver").finish_non_exhaustive()
    }
}

impl FileResolver {
    pub(crate) fn new(base: Arc<DohResolver>) -> Self {
        Self {
            base,
            hosts: Mutex::default(),
        }
    }

    fn slot(&self, host: &str) -> Slot {
        self.hosts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(host.to_owned())
            .or_default()
            .clone()
    }

    pub(crate) fn sample(&self, response: &reqwest::Response) -> Option<Sample> {
        let host = response.url().host_str()?;
        let peer = response.remote_addr()?.ip();
        if download_cap_active() {
            return None;
        }
        let slot = self
            .hosts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(host)?
            .clone();
        let routes = slot.try_lock().ok()?.clone()?;
        routes.sample(peer)
    }
}

impl Resolve for FileResolver {
    fn resolve(&self, name: HttpName) -> Resolving {
        let host = name.as_str().trim_end_matches('.').to_ascii_lowercase();
        let resolver = self.base.0.clone();
        if !content_host(&host) || resolver.upstreams.is_empty() || resolver.uses_system_dns(&host)
        {
            return self.base.resolve(name);
        }
        let slot = self.slot(&host);
        Box::pin(async move {
            let routes = cached_routes(&slot, candidates(&resolver, &host)).await?;
            Ok(Box::new(routes.ordered().into_iter()) as Addrs)
        })
    }
}

async fn cached_routes(
    slot: &Slot,
    lookup: impl Future<Output = std::io::Result<Routes>>,
) -> std::io::Result<Arc<Routes>> {
    let mut cached = slot.lock().await;
    if let Some(routes) = &*cached
        && routes.expires > Instant::now()
    {
        return Ok(routes.clone());
    }
    let routes = Arc::new(lookup.await?);
    *cached = Some(routes.clone());
    Ok(routes)
}

async fn candidates(resolver: &Resolver, host: &str) -> std::io::Result<Routes> {
    let query = Name::from_ascii(format!("{host}.")).map_err(std::io::Error::other)?;
    let queries = FuturesUnordered::new();
    queries.push(
        async {
            let addresses = system_addresses(host).await.ok()?;
            Some(Answer { addresses, ttl: 0 })
        }
        .boxed(),
    );
    for upstream in &resolver.upstreams {
        for family in [RecordType::A, RecordType::AAAA] {
            queries.push(upstream.query(&query, family).boxed());
        }
    }
    let mut answer = collect(queries).await.ok_or(std::io::ErrorKind::NotFound)?;
    if !download_cap_active()
        && answer.addresses.len() > 1
        && let Some(winner) = first_handshake(host, &answer.addresses).await
    {
        answer.addresses.swap(0, winner);
    }
    Ok(Routes::new(answer))
}

async fn collect(queries: impl futures::Stream<Item = Option<Answer>>) -> Option<Answer> {
    let mut replies = std::pin::pin!(queries.filter_map(std::future::ready));
    let mut addresses = Vec::new();
    let mut seen = HashSet::new();
    let mut ttl = u32::MAX;
    let mut until = tokio::time::Instant::now() + super::UPSTREAM_TIMEOUT;
    while let Ok(Some(answer)) = tokio::time::timeout_at(until, replies.next()).await {
        if answer.addresses.is_empty() {
            continue;
        }
        if addresses.is_empty() {
            until = tokio::time::Instant::now() + ANSWER_GRACE;
        }
        ttl = ttl.min(answer.ttl);
        addresses.extend(
            answer
                .addresses
                .into_iter()
                .filter(|addr| seen.insert(*addr)),
        );
    }
    (!addresses.is_empty()).then_some(Answer { addresses, ttl })
}

// A TUN proxy can accept TCP locally before it has connected to the CDN.
async fn first_handshake(host: &str, addresses: &[SocketAddr]) -> Option<usize> {
    let name = ServerName::try_from(host.to_owned()).ok()?;
    let tls = crate::tls::handshake_config().ok()?;
    let connector = TlsConnector::from(Arc::new(tls));
    let connect = |ip| {
        let connector = connector.clone();
        let name = name.clone();
        async move {
            let _permit = HANDSHAKES.acquire().await.ok()?;
            let socket = tokio::net::TcpStream::connect(SocketAddr::new(ip, 443))
                .await
                .ok()?;
            connector.connect(name, socket).await.ok()?;
            Some(())
        }
    };
    timeout(HANDSHAKE_BUDGET, race(addresses, connect))
        .await
        .ok()
        .flatten()
}

async fn race<F: Future<Output = Option<()>>>(
    addresses: &[SocketAddr],
    connect: impl Fn(IpAddr) -> F,
) -> Option<usize> {
    let mut attempts = FuturesUnordered::new();
    for (index, addr) in addresses.iter().enumerate() {
        let result = connect(addr.ip());
        attempts.push(async move { result.await.map(|()| index) });
    }
    while let Some(result) = attempts.next().await {
        if result.is_some() {
            return result;
        }
    }
    None
}

struct Routes {
    expires: Instant,
    addresses: Vec<SocketAddr>,
    history: Mutex<History>,
}

#[derive(Default)]
struct History {
    rates: HashMap<IpAddr, f64>,
    tried: HashSet<IpAddr>,
    connections: usize,
    last_trial: Option<Instant>,
}

impl History {
    fn record(&mut self, peer: IpAddr, rate: f64) {
        self.rates
            .entry(peer)
            .and_modify(|old| *old = if rate == 0. { 0. } else { (*old + rate) / 2. })
            .or_insert(rate);
    }

    fn rank(&mut self, addresses: &mut [SocketAddr]) {
        self.connections += 1;
        // A failed body ranks below unmeasured peers. Stable ties keep the TLS winner first.
        let rate = |addr: &SocketAddr| {
            self.rates
                .get(&addr.ip())
                .copied()
                .unwrap_or(f64::MIN_POSITIVE)
        };
        addresses.sort_by(|a, b| rate(b).total_cmp(&rate(a)));
        // The first batch of ranges can open before any body has produced a rate.
        if (self.connections < 4 && self.rates.is_empty())
            || self
                .last_trial
                .is_some_and(|last| last.elapsed() < TRIAL_INTERVAL)
        {
            return;
        }
        if let Some((index, addr)) = addresses.iter().enumerate().skip(1).find(|(_, addr)| {
            !self.tried.contains(&addr.ip()) && !self.rates.contains_key(&addr.ip())
        }) {
            self.tried.insert(addr.ip());
            self.last_trial = Some(Instant::now());
            addresses.swap(0, index);
        }
    }
}

impl Routes {
    fn new(answer: Answer) -> Self {
        let ttl = Duration::from_secs(u64::from(answer.ttl)).max(MIN_CACHE_TTL);
        Self {
            expires: Instant::now() + ttl,
            addresses: answer.addresses,
            history: Mutex::default(),
        }
    }

    fn ordered(&self) -> Vec<SocketAddr> {
        let mut addresses = self.addresses.clone();
        if addresses.len() < 2 || download_cap_active() {
            return addresses;
        }
        self.history
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .rank(&mut addresses);
        addresses
    }

    fn sample(self: &Arc<Self>, peer: IpAddr) -> Option<Sample> {
        if self.addresses.len() < 2 || !self.addresses.iter().any(|addr| addr.ip() == peer) {
            return None;
        }
        Some(Sample {
            routes: self.clone(),
            peer,
            started: Instant::now(),
            bytes: 0,
        })
    }

    fn record(&self, peer: IpAddr, rate: f64) {
        if download_cap_active() {
            return;
        }
        self.history
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .record(peer, rate);
    }
}

pub(crate) struct Sample {
    routes: Arc<Routes>,
    peer: IpAddr,
    started: Instant,
    bytes: usize,
}

impl Sample {
    pub(crate) fn observe(&mut self, result: &Result<Option<Bytes>, FetchError>) {
        match result {
            Ok(Some(chunk)) => self.bytes += chunk.len(),
            Ok(None) => return self.finish(),
            Err(_) => return self.routes.record(self.peer, 0.),
        }
        if self.bytes >= 256 * 1024 && self.started.elapsed() >= SAMPLE_WINDOW {
            self.finish();
            self.started = Instant::now();
            self.bytes = 0;
        }
    }

    fn finish(&self) {
        let elapsed = self.started.elapsed();
        if self.bytes >= 128 * 1024 && elapsed >= RATE_MIN_WINDOW {
            self.routes
                .record(self.peer, self.bytes as f64 / elapsed.as_secs_f64());
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/network/src/dns/download.rs"]
mod tests;
