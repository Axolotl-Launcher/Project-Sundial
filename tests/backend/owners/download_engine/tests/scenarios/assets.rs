// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    DownloadEngine, Duration, Fault, Instant, Lab, MIB, Network, NonZeroU64, Origin, Relaxed,
    ReqwestNetwork, routes,
};
use axlauncher_download_engine::DownloadPolicy;
use axlauncher_network_spi::{DownloadObservation, FetchError, Gate, TransportFailure};
use std::sync::{OnceLock, atomic::AtomicUsize};

const OFFICIAL: &str = "https://resources.download.minecraft.net/ab/hash";

impl Lab {
    pub(super) async fn new(scenario: u8, content: bool) -> Self {
        let start = Instant::now();
        let official = Origin::start(move |i| official_fault(scenario, i)).await;
        let mirror = Origin::start(move |_| Fault {
            latency: Duration::from_millis(match scenario {
                10 | 11 | 14 => 100,
                12 => 40,
                13 => 30,
                _ => 0,
            }),
            tamper: scenario == 6,
            ..Fault::default()
        })
        .await;
        let paths = (1..=20)
            .map(|i| i * MIB)
            .chain([4096, 16384, 65536, 500 * MIB])
            .map(|n| {
                (
                    n,
                    [
                        format!("{}/{n}", official.url),
                        format!("{}/{n}", mirror.url),
                    ],
                )
            })
            .collect();
        let mut policy = DownloadPolicy::default();
        if scenario == 15
            && let Ok(cap) = std::env::var("ASSET_CAP")
        {
            policy.connections_per_host = cap.parse().unwrap();
        }
        let engine = DownloadEngine::new(policy);
        if scenario == 7 {
            engine.set_speed_limit(NonZeroU64::new(2 * MIB as u64));
        }
        let routes = routes(scenario, content);
        if scenario == 14 {
            seed_open_circuit(&routes);
        }
        Self {
            engine,
            paths,
            official,
            mirror,
            routes,
            client: ReqwestNetwork::desktop().unwrap(),
            scenario,
            content,
            measurements: Measurements::default(),
            start,
        }
    }
}
fn seed_open_circuit(routes: &ReqwestNetwork) {
    for _ in 0..5 {
        routes.observe_download(OFFICIAL, DownloadObservation::AttemptTimeout(0));
    }
}
fn official_fault(scenario: u8, i: usize) -> Fault {
    match scenario {
        2 => Fault {
            latency: Duration::from_millis(300),
            stall: if i.is_multiple_of(50) {
                Duration::from_secs(10)
            } else {
                Duration::ZERO
            },
            ..Fault::default()
        },
        4 => Fault {
            rate: 20 * 1024,
            ..Fault::default()
        },
        10 | 11 | 14 => Fault {
            latency: Duration::from_millis(40),
            ..Fault::default()
        },
        12 | 13 | 15 => Fault {
            latency: Duration::from_millis(match scenario {
                12 => 200,
                13 => 400,
                _ => std::env::var("RTT").map_or(40, |s| s.parse().unwrap()),
            }),
            ..Fault::default()
        },
        _ => Fault::default(),
    }
}

#[derive(Default)]
pub(super) struct Measurements {
    attempts: AtomicUsize,
    resets: AtomicUsize,
    mirror_active: AtomicUsize,
    mirror_peak: AtomicUsize,
    after_five: [AtomicUsize; 2],
    active: AtomicUsize,
    peak: AtomicUsize,
    first: OnceLock<Duration>,
    at32: OnceLock<Duration>,
    opened: AtomicUsize,
    pub(super) hedges: AtomicUsize,
}

pub(super) struct RequestGuard<'a>(&'a AtomicUsize);
impl Drop for RequestGuard<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Relaxed);
    }
}
impl Lab {
    pub(super) async fn inject(&self, url: &str) -> Result<(), FetchError> {
        if url.starts_with(super::MIRROR) || !matches!(self.scenario, 10 | 11) {
            return Ok(());
        }
        let i = self.measurements.attempts.fetch_add(1, Relaxed);
        if self.scenario == 10 && (64..72).contains(&i)
            || self.scenario == 11 && i >= 64 && self.start.elapsed() < Duration::from_secs(5)
        {
            // Fail the submitted origin, outside the loopback client's independent circuit.
            tokio::time::sleep(Duration::from_millis(10)).await;
            self.measurements.resets.fetch_add(1, Relaxed);
            return Err(FetchError::Transport {
                kind: TransportFailure::Reset,
                detail: "injected reset".into(),
            });
        }
        Ok(())
    }
    fn observe(&self, mirror: bool) -> RequestGuard<'_> {
        let m = &self.measurements;
        if mirror {
            let n = m.mirror_active.fetch_add(1, Relaxed) + 1;
            m.mirror_peak.fetch_max(n, Relaxed);
            return RequestGuard(&m.mirror_active);
        }
        let depth = m.active.fetch_add(1, Relaxed) + 1;
        m.peak.fetch_max(depth, Relaxed);
        let elapsed = self.start.elapsed();
        let recovered = match self.scenario {
            10 => m.resets.load(Relaxed) >= 8,
            11 => elapsed >= Duration::from_secs(5),
            _ => true,
        };
        if recovered {
            m.first.get_or_init(|| elapsed);
        }
        if recovered && depth >= 32 {
            m.at32.get_or_init(|| elapsed);
        }
        RequestGuard(&m.active)
    }
    pub(super) async fn measured(
        &self,
        url: &str,
        protocol: super::DownloadProtocol,
        range: Option<super::RangeRequest<'_>>,
    ) -> Result<super::DownloadResponse<impl super::DownloadBody>, FetchError> {
        let mirror = url.starts_with(super::MIRROR);
        let guard = self.observe(mirror);
        let size: usize = url.rsplit('/').next().unwrap().parse().unwrap();
        let address = &self.paths[&size][usize::from(mirror)];
        let response = self.client.open_download(address, protocol, range).await?;
        Ok(super::DownloadResponse {
            length: response.length,
            representation: response.representation,
            range: response.range,
            body: MeasuredBody {
                inner: response.body,
                _guard: guard,
                start: self.start,
                after: &self.measurements.after_five[usize::from(mirror)],
            },
        })
    }
    pub(super) fn gates(&self, items: &[axlauncher_network_spi::DownloadCandidate]) {
        if self.scenario >= 10
            && items
                .iter()
                .any(|c| c.url.starts_with("https://resources.") && matches!(c.gate, Gate::Open(_)))
        {
            self.measurements.opened.store(1, Relaxed);
        }
    }
    pub(super) fn report_assets(&self) {
        let m = &self.measurements;
        println!(
            "peak_mirror={:?} injected_resets={:?} bytes_after_5s={:?}",
            m.mirror_peak, m.resets, m.after_five
        );
        assert!(m.mirror_peak.load(Relaxed) <= if self.content { 4 } else { 16 });
        assert!(m.hedges.load(Relaxed) <= 8);
        println!(
            "peak_hedges={:?} peak_official={:?} open_seen={:?} first_healthy={:?} at32={:?} window={}",
            m.hedges,
            m.peak,
            m.opened,
            m.first.get(),
            m.at32.get(),
            self.engine.stats().window
        );
    }
}

struct MeasuredBody<'a, B> {
    inner: B,
    _guard: RequestGuard<'a>,
    start: Instant,
    after: &'a AtomicUsize,
}
impl<B: super::DownloadBody> super::DownloadBody for MeasuredBody<'_, B> {
    async fn next_chunk(&mut self) -> Result<Option<bytes::Bytes>, FetchError> {
        let chunk = self.inner.next_chunk().await?;
        if let Some(bytes) = &chunk
            && self.start.elapsed() >= Duration::from_secs(5)
        {
            self.after.fetch_add(bytes.len(), Relaxed);
        }
        Ok(chunk)
    }
}

pub(super) async fn pace(enabled: bool, i: usize) {
    if enabled {
        tokio::time::sleep(Duration::from_secs((i / 8) as u64 * 2)).await;
    }
}
