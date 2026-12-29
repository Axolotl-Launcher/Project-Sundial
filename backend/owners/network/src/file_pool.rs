// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Independent connection pools that spread multiplexed file transfers.
//!
//! One HTTP/2 connection caps throughput at its flow-control window per round
//! trip and stalls every stream when it loses a packet. Each shard owns its own
//! pool, so a burst of requests to one origin uses several connections.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::time::Instant;

use crate::dns::download::FileResolver;
use axlauncher_network_spi::{DownloadProtocol, FetchError};
use reqwest::{Client, ClientBuilder};
use url::Url;

pub(crate) mod handshake;
use handshake::Shard;

/// Timeout for connecting to a download file pool.
const CONNECT_TIMEOUT: std::time::Duration = Duration::from_secs(8);
/// Timeout for file pool HEAD probes.
const HEAD_TIMEOUT: std::time::Duration = Duration::from_secs(2);
/// Extra cooldown after a file pool failure.
const COOLDOWN_MARGIN: std::time::Duration = Duration::from_secs(30);
/// Connection pools per multiplexed file client.
const SHARDS: usize = 8;

/// Large enough for about 100 MiB/s per connection at a 150 ms round trip.
const CONNECTION_WINDOW: u32 = 16 * 1024 * 1024;
const STREAM_WINDOW: u32 = 4 * 1024 * 1024;
/// A silent connection fails within seconds instead of holding its streams.
const KEEP_ALIVE_INTERVAL: Duration = Duration::from_secs(10);
const KEEP_ALIVE_TIMEOUT: Duration = Duration::from_secs(5);

/// The shared client configuration for one network provider.
#[derive(Clone)]
pub(super) struct ClientFactory {
    pub(super) resolver: Arc<FileResolver>,
    pub(super) trust: &'static crate::tls::TrustAnchors,
    pub(super) user_agent: String,
    pub(super) policy: super::redirects::Policy,
}

impl ClientFactory {
    pub(super) fn builder(&self) -> ClientBuilder {
        Client::builder()
            .tls_certs_only(self.trust.certificates.iter().cloned())
            .dns_resolver(self.resolver.clone())
            .user_agent(&self.user_agent)
            .redirect(self.policy.redirects())
            .pool_idle_timeout(Duration::from_secs(15 * 60))
            // Reqwest's connect_timeout wraps every custom layer, including
            // our wait for a send slot. Time just the underlying connector.
            .connector_layer(tower::timeout::TimeoutLayer::new(CONNECT_TIMEOUT))
    }
}

pub(super) fn build_client(builder: ClientBuilder) -> Result<Client, FetchError> {
    builder
        .build()
        .map_err(|error| FetchError::Fatal(error.to_string()))
}

/// Clients for each file transfer protocol.
#[derive(Debug)]
pub(super) struct FileTransports {
    pub(super) resolver: Option<Arc<FileResolver>>,
    pub(super) auto: FilePool,
    pub(super) http1: Client,
    // Idle sockets bypass the connector. A request still waiting on its
    // origin may only use a fresh connection, including after a redirect.
    pub(super) pending_http1: Option<Client>,
    pub(super) http2: FilePool,
}

impl FileTransports {
    fn build(factory: &ClientFactory) -> Result<Self, FetchError> {
        Ok(Self {
            auto: FilePool::build(|| factory.builder())?,
            http1: build_client(factory.builder().http1_only())?,
            pending_http1: Some(build_client(handshake::client(
                factory.builder().http1_only().pool_max_idle_per_host(0),
            ))?),
            http2: FilePool::build(|| factory.builder().http2_prior_knowledge())?,
            resolver: Some(factory.resolver.clone()),
        })
    }

    pub(super) fn http1(&self) -> &Client {
        if handshake::deferred()
            && let Some(pending) = &self.pending_http1
        {
            return pending;
        }
        &self.http1
    }

    pub(super) fn sample(
        &self,
        response: &reqwest::Response,
    ) -> Option<crate::dns::download::Sample> {
        self.resolver.as_ref()?.sample(response)
    }
}

/// File transfer clients built on the first transfer.
///
/// The sharded pools hold most of a provider's clients, so a provider used
/// only for metadata never builds them.
pub(super) struct FileClients {
    factory: Option<ClientFactory>,
    transports: OnceLock<Result<FileTransports, String>>,
    warmed: Mutex<HashMap<(String, DownloadProtocol), Arc<Warmup>>>,
}

impl FileClients {
    pub(super) fn ready(transports: FileTransports) -> Self {
        Self {
            warmed: Mutex::default(),
            factory: None,
            transports: OnceLock::from(Ok(transports)),
        }
    }

    pub(super) fn lazy(factory: ClientFactory) -> Self {
        Self {
            warmed: Mutex::default(),
            factory: Some(factory),
            transports: OnceLock::new(),
        }
    }

    pub(super) fn get(&self) -> Result<&FileTransports, FetchError> {
        self.transports
            .get_or_init(|| {
                let factory = self
                    .factory
                    .as_ref()
                    .ok_or("file transfer clients are unavailable")?;
                FileTransports::build(factory).map_err(|error| error.to_string())
            })
            .as_ref()
            .map_err(|error| FetchError::Fatal(error.clone()))
    }

    pub(super) async fn preconnect(&self, origin: &str, protocol: DownloadProtocol) -> bool {
        if self.factory.is_none() {
            return false;
        }
        let Ok(files) = self.get() else { return false };
        // A bounded HEAD primes the actual transfer pool without copying paths or queries.
        let head = async |client: &Client| {
            let response = client
                .head(origin)
                .timeout(HEAD_TIMEOUT)
                .send()
                .await
                .map_err(|_| ())?;
            // CDN roots can deny listings even when individual files are public.
            match response.status().as_u16() {
                408 | 429 | 500..=599 => Err(()),
                _ => Ok(()),
            }
        };
        let request = async {
            match protocol {
                DownloadProtocol::Http1 => head(&files.http1).await,
                DownloadProtocol::Automatic => files.auto.preconnect(origin, head).await,
                DownloadProtocol::Http2 => files.http2.preconnect(origin, head).await,
            }
        };
        self.warm_once(
            origin,
            protocol,
            crate::redirects::PRECONNECT.scope((), request),
        )
        .await
    }

    async fn warm_once<T, E>(
        &self,
        origin: &str,
        protocol: DownloadProtocol,
        request: impl Future<Output = Result<T, E>>,
    ) -> bool {
        let warmup = self
            .warmed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entry((origin.to_owned(), protocol))
            .or_default()
            .clone();
        let Ok(_guard) = warmup.first.try_lock() else {
            return false;
        };
        if warmup.ready.load(Ordering::Acquire) {
            return true;
        }
        let ready = request.await.is_ok();
        warmup.ready.store(ready, Ordering::Release);
        ready
    }
    pub(super) fn is_built(&self) -> bool {
        self.transports.get().is_some()
    }
}

impl std::fmt::Debug for FileClients {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FileClients")
            .field("built", &self.is_built())
            .finish_non_exhaustive()
    }
}

/// Clients for file transfers whose protocol may multiplex requests.
#[derive(Debug, Clone)]
pub(super) struct FilePool {
    shards: Arc<[Shard]>,
    origins: Arc<Mutex<HashMap<String, Arc<OriginPool>>>>,
}

#[derive(Debug, Default)]
struct OriginPool {
    next: AtomicUsize,
    warmups: [Warmup; SHARDS],
    limited: Mutex<Option<(Instant, Duration)>>,
}

/// Lets one request per origin establish a shard's connection before the rest.
///
/// Without it, a cold burst opens one TLS connection per request because the
/// pool only learns the negotiated protocol after the first handshake.
#[derive(Debug, Default)]
struct Warmup {
    ready: AtomicBool,
    first: tokio::sync::Mutex<()>,
}

impl FilePool {
    pub(super) fn build(builder: impl Fn() -> ClientBuilder) -> Result<Self, FetchError> {
        let shards = (0..SHARDS)
            .map(|_| {
                handshake::client(tuned(builder()))
                    .build()
                    .map(Shard::new)
                    .map_err(|error| FetchError::Fatal(error.to_string()))
            })
            .collect::<Result<Arc<[_]>, _>>()?;
        Ok(Self::from_shards(shards))
    }

    /// A pool that sends every request through one caller-supplied client.
    pub(super) fn single(client: Client) -> Self {
        Self::from_shards(Arc::new([Shard::new(client)]))
    }

    fn from_shards(shards: Arc<[Shard]>) -> Self {
        Self {
            shards,
            origins: Arc::default(),
        }
    }

    fn origin(&self, url: &str) -> Arc<OriginPool> {
        let Ok(url) = Url::parse(url) else {
            return Arc::default();
        };
        let key = url.origin().ascii_serialization();
        let mut origins = self
            .origins
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Arc::clone(origins.entry(key).or_default())
    }

    async fn preconnect(
        &self,
        url: &str,
        head: impl AsyncFnOnce(&Client) -> Result<(), ()>,
    ) -> Result<(), ()> {
        self.origin(url).preconnect(&self.shards, head).await
    }

    pub(super) async fn send<T>(
        &self,
        url: &str,
        send: impl AsyncFnOnce(&Client) -> Result<T, FetchError>,
    ) -> Result<T, FetchError> {
        self.origin(url).send(&self.shards, send).await
    }
}

impl OriginPool {
    // Warming a connection should leave its shard next in line for the file.
    async fn preconnect(
        &self,
        shards: &[Shard],
        head: impl AsyncFnOnce(&Client) -> Result<(), ()>,
    ) -> Result<(), ()> {
        let index = self.index(self.next.load(Ordering::Relaxed), shards.len());
        let slot = &self.warmups[index];
        slot.admit(shards[index].preconnect(head)).await
    }

    async fn send<T>(
        &self,
        shards: &[Shard],
        send: impl AsyncFnOnce(&Client) -> Result<T, FetchError>,
    ) -> Result<T, FetchError> {
        let sequence = self.next.fetch_add(1, Ordering::Relaxed);
        let index = self.index(sequence, shards.len());
        let slot = &self.warmups[index];
        let result = slot.admit(shards[index].send(send)).await;
        if let Err(FetchError::HttpRetryable {
            status: 429,
            retry_after,
        }) = &result
        {
            slot.ready.store(false, Ordering::Release);
            self.limit(retry_after.unwrap_or_default());
        }
        result
    }

    // A keep-alive connection can still occupy the server's last slot.
    // Match the engine's post-cooldown window. The engine owns retries.
    fn limit(&self, retry: Duration) {
        let mut limit = self
            .limited
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let duration = retry.saturating_add(COOLDOWN_MARGIN);
        if limit.is_none_or(|(at, ttl)| ttl.saturating_sub(at.elapsed()) < duration) {
            *limit = Some((Instant::now(), duration));
        }
    }

    fn index(&self, sequence: usize, count: usize) -> usize {
        let limit = *self
            .limited
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if limit.is_none_or(|(at, ttl)| at.elapsed() >= ttl) {
            return sequence % count;
        }

        // Snapshot the accepted pools once. A late success can make another
        // connection available while we choose among the previous ones.
        let mut ready = [0; SHARDS];
        let mut n = 0;
        let accepted = (0..count).filter(|&i| self.warmups[i].ready.load(Ordering::Acquire));
        for index in accepted {
            ready[n] = index;
            n += 1;
        }
        if n == 0 {
            return sequence % count;
        }
        ready[sequence % n]
    }
}

impl Warmup {
    async fn admit<T, E>(&self, request: impl Future<Output = Result<T, E>>) -> Result<T, E> {
        if self.ready.load(Ordering::Acquire) {
            return request.await;
        }
        let first = self.first.lock().await;
        if self.ready.load(Ordering::Acquire) {
            drop(first);
            return request.await;
        }
        let result = request.await;
        if result.is_ok() {
            self.ready.store(true, Ordering::Release);
        }
        drop(first);
        result
    }
}

fn tuned(builder: ClientBuilder) -> ClientBuilder {
    builder
        .http2_initial_connection_window_size(CONNECTION_WINDOW)
        .http2_initial_stream_window_size(STREAM_WINDOW)
        .http2_keep_alive_interval(KEEP_ALIVE_INTERVAL)
        .http2_keep_alive_timeout(KEEP_ALIVE_TIMEOUT)
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/network/src/file_pool.rs"]
mod tests;
