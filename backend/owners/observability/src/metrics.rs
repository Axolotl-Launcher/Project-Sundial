// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};

const DURATION_BUCKETS_MICROS: [u64; 16] = [
    1_000,
    5_000,
    10_000,
    25_000,
    50_000,
    100_000,
    250_000,
    500_000,
    1_000_000,
    2_500_000,
    5_000_000,
    10_000_000,
    30_000_000,
    60_000_000,
    120_000_000,
    300_000_000,
];

#[derive(Clone, Debug, Default)]
pub struct Metrics(Arc<MetricsInner>);

#[derive(Debug, Default)]
struct MetricsInner {
    counters: Mutex<BTreeMap<&'static str, Arc<AtomicU64>>>,
    gauges: Mutex<BTreeMap<&'static str, Arc<AtomicI64>>>,
    histograms: Mutex<BTreeMap<String, Arc<HistogramState>>>,
}

static GLOBAL: OnceLock<Metrics> = OnceLock::new();

impl Metrics {
    pub fn global() -> Metrics {
        GLOBAL.get_or_init(Metrics::default).clone()
    }

    pub fn counter(&self, name: &'static str) -> Counter {
        let mut counters = self.0.counters.lock().expect("metrics counters");
        let value = counters
            .entry(name)
            .or_insert_with(|| Arc::new(AtomicU64::new(0)));
        Counter {
            value: Arc::clone(value),
        }
    }

    pub fn gauge(&self, name: &'static str) -> Gauge {
        let mut gauges = self.0.gauges.lock().expect("metrics gauges");
        let value = gauges
            .entry(name)
            .or_insert_with(|| Arc::new(AtomicI64::new(0)));
        Gauge {
            value: Arc::clone(value),
        }
    }

    pub fn histogram(&self, name: &'static str) -> Histogram {
        let mut histograms = self
            .0
            .histograms
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let value = histograms
            .entry(name.to_owned())
            .or_insert_with(|| Arc::new(HistogramState::default()));
        Histogram {
            value: Arc::clone(value),
        }
    }

    pub fn download_ttfb(&self, origin: u64, duration: Duration) {
        let mut histograms = self.0.histograms.lock().expect("metrics histograms");
        let mut key = format!("{}.{origin:016x}", crate::metric::DOWNLOAD_TTFB);
        if histograms.len() >= 256 && !histograms.contains_key(&key) {
            key = format!("{}.other", crate::metric::DOWNLOAD_TTFB);
        }
        Histogram {
            value: histograms.entry(key).or_default().clone(),
        }
        .observe(duration);
    }

    pub fn sync_discard_counts(&self) {
        use axlauncher_expected_discard::DiscardReason;
        for (reason, count) in axlauncher_expected_discard::discard_counts() {
            let name = match reason {
                DiscardReason::ReceiverGone => crate::metric::DISCARD_RECEIVER_GONE,
                DiscardReason::EntityGone => crate::metric::DISCARD_ENTITY_GONE,
                DiscardReason::BestEffortCleanup => crate::metric::DISCARD_BEST_EFFORT_CLEANUP,
                DiscardReason::WakeAlreadyPending => crate::metric::DISCARD_WAKE_ALREADY_PENDING,
                DiscardReason::ObserverPanicked => crate::metric::DISCARD_OBSERVER_PANICKED,
                DiscardReason::InfallibleFormat => crate::metric::DISCARD_INFALLIBLE_FORMAT,
                DiscardReason::CredentialStripUnsupported => {
                    crate::metric::DISCARD_CREDENTIAL_STRIP_UNSUPPORTED
                }
                DiscardReason::BestEffortTimeout => crate::metric::DISCARD_BEST_EFFORT_TIMEOUT,
                DiscardReason::WatchSenderGone => crate::metric::DISCARD_WATCH_SENDER_GONE,
                DiscardReason::ScoreSaturated => crate::metric::DISCARD_SCORE_SATURATED,
                DiscardReason::EventPublishBestEffort => {
                    crate::metric::DISCARD_EVENT_PUBLISH_BEST_EFFORT
                }
                DiscardReason::CacheWriteBestEffort => {
                    crate::metric::DISCARD_CACHE_WRITE_BEST_EFFORT
                }
                DiscardReason::BackgroundTaskFailed => {
                    crate::metric::DISCARD_BACKGROUND_TASK_FAILED
                }
                DiscardReason::QueueFull => crate::metric::DISCARD_QUEUE_FULL,
                DiscardReason::LogWriteBestEffort => crate::metric::DISCARD_LOG_WRITE_BEST_EFFORT,
            };
            let counter = self.counter(name);
            counter.add(count.saturating_sub(counter.get()));
        }
    }

    pub fn snapshot(&self) -> MetricsSnapshot {
        let counters = self
            .0
            .counters
            .lock()
            .expect("metrics counters")
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.load(Ordering::Relaxed)))
            .collect();
        let gauges = self
            .0
            .gauges
            .lock()
            .expect("metrics gauges")
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.load(Ordering::Relaxed)))
            .collect();
        let histograms = self
            .0
            .histograms
            .lock()
            .expect("metrics histograms")
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.snapshot()))
            .collect();
        MetricsSnapshot {
            counters,
            gauges,
            histograms,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Counter {
    value: Arc<AtomicU64>,
}

impl Counter {
    pub fn inc(&self) {
        self.add(1);
    }

    pub fn add(&self, amount: u64) {
        self.value.fetch_add(amount, Ordering::Relaxed);
    }

    pub fn get(&self) -> u64 {
        self.value.load(Ordering::Relaxed)
    }
}

#[derive(Clone, Debug)]
pub struct Gauge {
    value: Arc<AtomicI64>,
}

impl Gauge {
    pub fn set(&self, value: i64) {
        self.value.store(value, Ordering::Relaxed);
    }

    pub fn add(&self, amount: i64) {
        self.value.fetch_add(amount, Ordering::Relaxed);
    }

    pub fn get(&self) -> i64 {
        self.value.load(Ordering::Relaxed)
    }
}

#[derive(Clone, Debug)]
pub struct Histogram {
    value: Arc<HistogramState>,
}

impl Histogram {
    pub fn observe(&self, duration: Duration) {
        self.value
            .observe(duration.as_micros().min(u128::from(u64::MAX)) as u64);
    }

    pub fn observe_micros(&self, micros: u64) {
        self.value.observe(micros);
    }

    pub fn snapshot(&self) -> HistogramSnapshot {
        self.value.snapshot()
    }
}

#[derive(Debug, Default)]
struct HistogramState {
    count: AtomicU64,
    sum_micros: AtomicU64,
    overflow: AtomicU64,
    buckets: [AtomicU64; DURATION_BUCKETS_MICROS.len()],
}

impl HistogramState {
    fn observe(&self, micros: u64) {
        self.count.fetch_add(1, Ordering::Relaxed);
        self.sum_micros.fetch_add(micros, Ordering::Relaxed);
        match DURATION_BUCKETS_MICROS
            .iter()
            .position(|upper| micros <= *upper)
        {
            Some(index) => {
                self.buckets[index].fetch_add(1, Ordering::Relaxed);
            }
            None => {
                self.overflow.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    fn snapshot(&self) -> HistogramSnapshot {
        let mut cumulative = 0;
        let buckets = DURATION_BUCKETS_MICROS
            .iter()
            .zip(&self.buckets)
            .map(|(upper, count)| {
                cumulative += count.load(Ordering::Relaxed);
                HistogramBucket {
                    upper_micros: *upper,
                    count: cumulative,
                }
            })
            .collect();
        HistogramSnapshot {
            count: self.count.load(Ordering::Relaxed),
            sum_micros: self.sum_micros.load(Ordering::Relaxed),
            overflow: self.overflow.load(Ordering::Relaxed),
            buckets,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetricsSnapshot {
    pub counters: BTreeMap<String, u64>,
    pub gauges: BTreeMap<String, i64>,
    pub histograms: BTreeMap<String, HistogramSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistogramSnapshot {
    pub count: u64,
    pub sum_micros: u64,
    pub overflow: u64,
    pub buckets: Vec<HistogramBucket>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistogramBucket {
    pub upper_micros: u64,
    pub count: u64,
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/observability/src/metrics.rs"]
mod tests;
