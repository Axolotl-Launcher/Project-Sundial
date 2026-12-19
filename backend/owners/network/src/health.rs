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
pub use sources::{ALIYUN, BMCLAPI, MCIM, SourceName};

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
        let first = self.estimate.ttfb.unwrap_or(Duration::from_millis(250));
        (first.as_secs_f64() + body) * (1.0 + 4.0 * self.failure_rate)
    }
}
impl Entry {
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
            unresponsive: self.latency.is_none()
                && self.failures > 0.
                && self
                    .updated
                    .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_secs(15)),
        }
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
    fn degrade(&mut self, now: Instant) {
        let first = self.estimate(now).ttfb.unwrap_or_default().as_secs_f64();
        let fail = self.ratio();
        if (self.samples >= 10 && fail >= 0.3)
            || first > 3.0
            || (self.samples >= 5 && self.rate.is_some_and(|v| v < 65536.0))
        {
            self.degraded = true;
            self.recovering = None;
        } else if self.degraded && fail < 0.1 && first < 1.5 {
            self.degraded =
                now.duration_since(*self.recovering.get_or_insert(now)) < Duration::from_secs(30);
        } else {
            self.recovering = None;
        }
    }
    fn update(&mut self, now: Instant, weight: f64, ttfb: Option<Duration>) {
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
            self.failure(now, weight);
        }
        self.degrade(now);
    }
    fn success(&mut self, now: Instant, time: Duration) {
        if matches!(self.gate(now), Gate::Probe) {
            self.until = None;
            self.degraded = false;
            self.failures = 0.0;
            self.samples = 1;
            self.rate = None;
            self.srtt = None;
            self.deviation = 0.0;
        }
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
    fn failure(&mut self, now: Instant, weight: f64) {
        self.failures += weight;
        self.good = 0;
        if weight >= 1.0 {
            self.streak += 1;
        }
        if !matches!(self.gate(now), Gate::Open(_))
            && (self.streak >= 5
                || self.until.is_some()
                || (self.samples >= 10 && self.ratio() >= 0.5))
        {
            self.openings = (self.openings + 1).min(6);
            let base = (15u64 << (self.openings - 1)).min(300);
            let jitter = 0.8 + 0.4 * self.jitter;
            self.until = Some(now + Duration::from_secs_f64(base as f64 * jitter));
        }
    }

    fn check_integrity(&mut self, now: Instant, limit: Duration) {
        if self.integrity[0].is_some_and(|last| now - last <= limit) {
            self.until = Some(now + limit);
        }
    }
    fn observe(&mut self, now: Instant, sample: Observation) {
        match sample {
            Observation::Throughput { bytes, active }
                if !active.is_zero()
                    && (bytes >= 256 * 1024 || active >= Duration::from_secs(1)) =>
            {
                self.seen = Some(now);
                let rate = bytes as f64 / active.as_secs_f64();
                self.rate = Some(self.rate.map_or(rate, |old| old * 0.7 + 0.3 * rate));
                self.degrade(now);
            }
            Observation::Throughput { .. } => {}
            Observation::AttemptTimeout => self.update(now, 1., None),
            Observation::LostRace => self.update(now, 0.5, None),
            Observation::RangeUnsupported => self.unsupported = true,
            Observation::IntegrityMismatch => {
                let limit = Duration::from_secs(600);
                self.integrity = [self.integrity[1], Some(now)];
                self.check_integrity(now, limit);
            }
        }
    }
}

/// Measurements for desktop display. No candidate lookup or circuit admission occurs here.
pub struct HostSample {
    pub name: SourceName,
    pub gate: Gate,
    pub degraded: bool,
    pub latency: Option<Duration>,
    pub bytes_per_second: Option<u64>,
}

pub fn recent_sources() -> Vec<HostSample> {
    shared().recent(Instant::now())
}

impl Entry {
    fn sample(&self, origin: &Origin, now: Instant) -> Option<(Instant, HostSample)> {
        let Origin::Tuple(_, host, _) = origin else {
            return None;
        };
        let updated = self.seen?;
        let gate = self.gate(now);
        if self.active == 0
            && now.saturating_duration_since(updated) > Duration::from_secs(60)
            && !matches!(gate, Gate::Open(_))
        {
            return None;
        }
        Some((
            updated,
            HostSample {
                name: sources::display_name(&host.to_string()),
                gate,
                degraded: self.degraded,
                latency: self.latency,
                bytes_per_second: self.rate.map(|rate| rate.round() as u64),
            },
        ))
    }
}

impl Book {
    fn recent(&self, now: Instant) -> Vec<HostSample> {
        let entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut samples = entries
            .iter()
            .filter_map(|(origin, entry)| entry.sample(origin, now))
            .collect::<Vec<_>>();
        drop(entries);
        samples.sort_by_key(|(updated, _)| std::cmp::Reverse(*updated));
        samples.into_iter().map(|(_, sample)| sample).collect()
    }

    fn with<T>(&self, url: &str, apply: impl FnOnce(&mut Entry, Instant) -> T) -> T {
        let Ok(url) = Url::parse(url) else {
            return apply(&mut Entry::default(), Instant::now());
        };
        use std::hash::{BuildHasher, RandomState};
        let key = url.origin();
        let seed = RandomState::new().hash_one(&key) as f64 / u64::MAX as f64;
        let mut entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        apply(
            entries.entry(key).or_insert_with(|| Entry {
                jitter: seed,
                ..Entry::default()
            }),
            Instant::now(),
        )
    }
    pub fn snapshot(&self, url: &str) -> Snapshot {
        self.with(url, |entry, now| {
            entry.degrade(now);
            Snapshot {
                gate: entry.gate(now),
                estimate: entry.estimate(now),
                failure_rate: entry.ratio(),
                degraded: entry.degraded,
                range_unsupported: entry.unsupported,
            }
        })
    }
    pub fn observe(&self, url: &str, sample: Observation) {
        self.with(url, |e, now| e.observe(now, sample));
    }
    pub fn record(&self, url: &str, elapsed: Duration, error: Option<&FetchError>) {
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
        self.with(url, |e, now| e.update(now, 1.0, time));
    }
    pub fn probe_earliest(&self, url: &str) {
        self.with(url, Entry::expire);
    }
    pub fn admit(self: &Arc<Self>, url: &str, mirror: bool) -> Option<Permit> {
        let probe = self.with(url, |e, now| e.reserve(now, mirror))?;
        Some(Permit {
            book: self.clone(),
            url: url.to_owned(),
            probe,
            streaming: false,
        })
    }
}
pub struct Permit {
    book: Arc<Book>,
    url: String,
    probe: bool,
    streaming: bool,
}
impl Permit {
    fn finish(self, elapsed: Duration, error: Option<&FetchError>) {
        self.book.record(&self.url, elapsed, error);
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        if !self.probe && !self.streaming {
            return;
        }
        self.book.with(&self.url, |entry, _| {
            entry.probes -= usize::from(self.probe);
            entry.active -= usize::from(self.streaming);
        });
    }
}

pub(super) struct TrackedBody<B> {
    body: B,
    permit: Option<Permit>,
    ttfb: Duration,
}

impl<B> TrackedBody<B> {
    pub(super) fn new(body: B, mut permit: Permit, ttfb: Duration) -> Self {
        permit.streaming = true;
        permit.book.with(&permit.url, |entry, now| {
            entry.active += 1;
            entry.seen = Some(now);
            entry.latency = Some(ttfb);
        });
        Self {
            body,
            permit: Some(permit),
            ttfb,
        }
    }
}

impl<B: axlauncher_network_spi::DownloadBody> axlauncher_network_spi::DownloadBody
    for TrackedBody<B>
{
    async fn next_chunk(&mut self) -> Result<Option<bytes::Bytes>, FetchError> {
        let result = self.body.next_chunk().await;
        // A cancelled hedge drops its permit without recording a success.
        if !matches!(result, Ok(Some(_)))
            && let Some(permit) = self.permit.take()
        {
            permit.finish(self.ttfb, result.as_ref().err());
        }
        result
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/network/src/health.rs"]
mod tests;
