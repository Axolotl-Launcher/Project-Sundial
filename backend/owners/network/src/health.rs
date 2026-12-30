// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Health belongs to the submitted origin, including redirected transfers.
use axlauncher_network_spi::{DownloadObservation as Observation, Estimate, FetchError, Gate};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::Duration;
use tokio::time::Instant;
use url::{Origin, Url};

mod sources;
pub use sources::{ALIYUN, BMCLAPI, HostSample, MCIM, SourceName, recent_sources};

/// Default time-to-first-byte estimate.
const DEFAULT_TTFB: std::time::Duration = Duration::from_millis(250);
/// Window before a silent source is considered unresponsive.
const UNRESPONSIVE_WINDOW: std::time::Duration = Duration::from_secs(15);
/// Window for recent loss statistics.
const RECENT_LOSS_WINDOW: std::time::Duration = Duration::from_secs(15);
/// Window before a degraded source recovers.
const DEGRADED_WINDOW: std::time::Duration = Duration::from_secs(30);
/// Minimum active window before health re-evaluation.
const MIN_ACTIVE_WINDOW: std::time::Duration = Duration::from_secs(1);
/// Window for transfer integrity checks.
const INTEGRITY_LIMIT: std::time::Duration = Duration::from_secs(600);

pub(super) fn shared() -> Arc<Book> {
    if cfg!(test) {
        return Arc::default();
    }
    static SHARED: LazyLock<Arc<Book>> = LazyLock::new(Arc::default);
    SHARED.clone()
}
#[derive(Default, Debug)]
pub struct Book(Mutex<HashMap<Origin, Entry>>);

#[derive(Default, Debug)]
struct Entry {
    generation: u64,
    assets: bool,
    lost: Option<Instant>,
    srtt: Option<f64>,
    deviation: f64,
    rate: Option<f64>,
    successes: f64,
    failures: f64,
    samples: u64,
    updated: Option<Instant>,
    seen: Option<Instant>,
    active: usize,
    latency: Option<Duration>,
    streak: u32,
    good: u32,
    integrity: [Option<Instant>; 2],
    jitter: f64,
    openings: u32,
    until: Option<Instant>,
    probes: usize,
    degraded: bool,
    recovering: Option<Instant>,
    unsupported: bool,
}

pub struct Snapshot {
    pub gate: Gate,
    pub degraded: bool,
    pub estimate: Estimate,
    pub failure_rate: f64,
    race_penalty: f64,
    pub range_unsupported: bool,
}
impl Snapshot {
    pub fn cost(&self, size: Option<u64>) -> f64 {
        let size = size.unwrap_or(4 << 20);
        let body = if size <= 1 << 20 {
            0.0
        } else {
            size as f64
                / self
                    .estimate
                    .bytes_per_second
                    .unwrap_or(4.0 * 1048576.0)
                    .max(1.0)
        };
        let first = self.estimate.ttfb.unwrap_or(DEFAULT_TTFB);
        (first.as_secs_f64() + body) * (1.0 + 4.0 * self.failure_rate) * self.race_penalty
    }
}
impl Entry {
    fn headers(&mut self, now: Instant, ttfb: Duration) {
        self.active += 1;
        self.seen = Some(now);
        self.latency = Some(ttfb);
    }
    fn release(&mut self, probe: bool, streaming: bool) {
        self.probes -= usize::from(probe);
        self.active -= usize::from(streaming);
    }

    fn expire(&mut self, now: Instant) {
        if self.until.is_some() {
            self.until = Some(now);
        }
    }
    fn reserve(&mut self, now: Instant, mirror: bool) -> Option<bool> {
        match self.gate(now) {
            Gate::Ready => Some(false),
            Gate::Probe if self.probes < if mirror { 1 } else { 2 } => {
                self.probes += 1;
                Some(true)
            }
            _ => None,
        }
    }
    fn estimate(&self, now: Instant) -> Estimate {
        Estimate {
            ttfb: self
                .srtt
                .map(|s| Duration::from_secs_f64(s + 4.0 * self.deviation)),
            bytes_per_second: self.rate,
            empirical: false,
            cold_loss: self.srtt.is_none() && self.recent_loss(now),
            unresponsive: self.latency.is_none()
                && self.failures > 0.
                && self
                    .updated
                    .is_some_and(|t| now.saturating_duration_since(t) < UNRESPONSIVE_WINDOW),
        }
    }
    fn recent_loss(&self, now: Instant) -> bool {
        self.lost
            .is_some_and(|t| now.saturating_duration_since(t) < RECENT_LOSS_WINDOW)
    }
    fn ratio(&self) -> f64 {
        let total = self.successes + self.failures;
        if total > 0.0 {
            self.failures / total
        } else {
            0.0
        }
    }
    fn gate(&self, now: Instant) -> Gate {
        match self.until {
            None => Gate::Ready,
            Some(t) if t > now => Gate::Open(t - now),
            Some(_) => Gate::Probe,
        }
    }
    fn degraded(&self, now: Instant) -> bool {
        self.degraded
            && self
                .recovering
                .is_none_or(|start| now.saturating_duration_since(start) < DEGRADED_WINDOW)
    }
    fn update_reliability(&mut self, now: Instant) {
        let fail = self.ratio();
        self.degraded = self.degraded(now);
        // A single error after a long idle period can dominate the decayed ratio.
        if self.samples >= 10 && self.failures > 2.0 && fail >= 0.3 {
            self.degraded = true;
            self.recovering = None;
        } else if self.degraded && fail < 0.1 {
            self.recovering.get_or_insert(now);
        } else {
            self.recovering = None;
        }
    }
    fn update(&mut self, now: Instant, ttfb: Option<Duration>) {
        self.seen = Some(now);
        if ttfb.is_some() {
            self.latency = ttfb;
        }
        let decay = self
            .updated
            .replace(now)
            .map_or(1.0, |last| 0.5_f64.powf((now - last).as_secs_f64() / 60.0));
        self.successes *= decay;
        self.failures *= decay;
        self.samples += 1;
        if let Some(time) = ttfb {
            self.success(now, time);
        } else {
            self.failure(now);
        }
        self.update_reliability(now);
    }
    fn success(&mut self, now: Instant, time: Duration) {
        if matches!(self.gate(now), Gate::Probe) {
            self.generation += 1;
            self.until = None;
            self.degraded = false;
            self.failures = 0.0;
            self.samples = 1;
            self.rate = None;
            self.srtt = None;
            self.deviation = 0.0;
        }
        self.lost = None;
        self.successes += 1.0;
        self.good += 1;
        self.streak = 0;
        if self.good >= 3 && self.until.is_none() {
            self.openings = 0;
        }
        let sample = time.as_secs_f64();
        let mean = self.srtt.map_or(sample, |old| old * 0.7 + sample * 0.3);
        self.deviation = self.deviation * 0.75 + (sample - mean).abs() * 0.25;
        self.srtt = Some(mean);
    }
    fn failure(&mut self, now: Instant) {
        self.failures += 1.;
        self.good = 0;
        self.streak += 1;
        if !matches!(self.gate(now), Gate::Open(_))
            && (self.streak >= 5
                || self.until.is_some()
                || (self.samples >= 10 && self.ratio() >= 0.5))
        {
            self.trip(now);
        }
    }
    fn trip(&mut self, now: Instant) {
        self.generation += 1;
        // Correlated stream failures on a warm CDN need independent confirmation.
        if self.assets && self.until.is_none() && self.srtt.is_some() {
            self.degraded = true;
            self.until = Some(now);
            return;
        }
        self.openings = (self.openings + 1).min(8);
        let initial = if self.assets { 3u64 } else { 15 };
        let base = (initial << (self.openings - 1)).min(300);
        let jitter = 0.8 + 0.4 * self.jitter;
        self.until = Some(now + Duration::from_secs_f64(base as f64 * jitter));
    }

    fn settle(&mut self, now: Instant, generation: u64, time: Option<Duration>) {
        if generation == self.generation {
            self.update(now, time);
        }
    }
    fn check_integrity(&mut self, now: Instant, limit: Duration) {
        if self.integrity[0].is_some_and(|last| now - last <= limit) {
            self.generation += 1;
            self.until = Some(now + limit);
        }
    }
    fn observe(&mut self, now: Instant, sample: Observation) {
        match sample {
            Observation::Throughput { bytes, active }
                if !active.is_zero() && (bytes >= 256 * 1024 || active >= MIN_ACTIVE_WINDOW) =>
            {
                self.seen = Some(now);
                let rate = bytes as f64 / active.as_secs_f64();
                self.rate = Some(self.rate.map_or(rate, |old| old * 0.7 + 0.3 * rate));
            }
            Observation::Throughput { .. } => {}
            Observation::AttemptTimeout(generation) => {
                self.settle(now, generation, None);
            }
            Observation::LostRace => self.lost = Some(now),
            Observation::RangeUnsupported => self.unsupported = true,
            Observation::IntegrityMismatch => {
                let limit = INTEGRITY_LIMIT;
                self.integrity = [self.integrity[1], Some(now)];
                self.check_integrity(now, limit);
            }
        }
    }
}

impl Book {
    fn with<T>(&self, url: &str, apply: impl FnOnce(&mut Entry, Instant) -> T) -> T {
        let Ok(url) = Url::parse(url) else {
            return apply(&mut Entry::default(), Instant::now());
        };
        use std::hash::{BuildHasher, RandomState};
        let key = url.origin();
        let mut entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        apply(
            entries.entry(key).or_insert_with_key(|key| Entry {
                assets: url.host_str() == Some("resources.download.minecraft.net"),
                jitter: RandomState::new().hash_one(key) as f64 / u64::MAX as f64,
                ..Entry::default()
            }),
            Instant::now(),
        )
    }
    pub fn snapshot(&self, url: &str) -> Snapshot {
        self.with(url, |entry, now| Snapshot {
            gate: entry.gate(now),
            estimate: entry.estimate(now),
            failure_rate: entry.ratio(),
            race_penalty: 1.0 + f64::from(entry.recent_loss(now)),
            degraded: entry.degraded(now),
            range_unsupported: entry.unsupported,
        })
    }
    pub fn observe(&self, url: &str, sample: Observation) {
        self.with(url, |e, now| e.observe(now, sample));
    }
    #[cfg(test)]
    fn record(&self, url: &str, elapsed: Duration, error: Option<&FetchError>) {
        self.settle(url, self.with(url, |e, _| e.generation), elapsed, error);
    }
    fn settle(&self, url: &str, generation: u64, elapsed: Duration, error: Option<&FetchError>) {
        let time = match error {
            None => Some(elapsed),
            Some(FetchError::HttpRetryable {
                status: 503,
                retry_after: Some(_),
            }) => return,
            Some(
                FetchError::Transport { .. }
                | FetchError::HttpRetryable {
                    status: 401 | 403 | 408 | 500..=599,
                    ..
                }
                | FetchError::Rejected {
                    status: 401 | 403 | 408 | 500..=599,
                    ..
                },
            ) => None,
            _ => return,
        };
        self.with(url, |e, now| {
            e.settle(now, generation, time);
        });
    }
    pub fn probe_earliest(&self, url: &str) {
        self.with(url, Entry::expire);
    }
    pub fn admit(self: &Arc<Self>, url: &str, mirror: bool) -> Option<Permit> {
        let (probe, generation) =
            self.with(url, |e, now| Some((e.reserve(now, mirror)?, e.generation)))?;
        Some(Permit {
            book: self.clone(),
            url: url.to_owned(),
            probe,
            generation,
            streaming: false,
        })
    }
}
pub struct Permit {
    generation: u64,
    book: Arc<Book>,
    url: String,
    probe: bool,
    streaming: bool,
}
impl Permit {
    pub(crate) fn headers(&mut self, ttfb: Duration) {
        self.streaming = true;
        self.book
            .with(&self.url, |entry, now| entry.headers(now, ttfb));
    }
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }
    pub(crate) fn record(&self, elapsed: Duration, error: Option<&FetchError>) {
        self.book.settle(&self.url, self.generation, elapsed, error);
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        if !self.probe && !self.streaming {
            return;
        }
        self.book.with(&self.url, |entry, _| {
            entry.release(self.probe, self.streaming)
        });
    }
}

#[cfg(test)]
use crate::tracked::TrackedBody;
#[cfg(test)]
#[path = "../../../../tests/backend/owners/network/src/health.rs"]
mod tests;
