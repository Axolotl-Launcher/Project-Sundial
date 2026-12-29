// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axlauncher_network_spi::FetchError;
use tokio::time::Instant;
use url::Origin;

/// Window before cached retry hints expire.
const EXPIRY_WINDOW: std::time::Duration = Duration::from_secs(30);

pub(crate) const RECOVERIES: usize = 3;
pub(crate) const FIRST_BACKOFF_MS: u64 = 500;
pub(crate) const COOLDOWN_JITTER_MS: u64 = 100;
pub(crate) const WAIT_LIMIT: Duration = Duration::from_secs(30);
const TOO_MANY_REQUESTS: u16 = 429;
const SERVICE_UNAVAILABLE: u16 = 503;

#[derive(Clone, Copy)]
pub(crate) struct Delay {
    started: Instant,
    duration: Duration,
}

impl Delay {
    pub(crate) fn new(duration: Duration) -> Self {
        Self {
            started: Instant::now(),
            duration,
        }
    }

    pub(crate) fn remaining(self) -> Duration {
        self.duration.saturating_sub(self.started.elapsed())
    }

    fn remaining_with(self, grace: Duration) -> Duration {
        self.duration
            .saturating_add(grace)
            .saturating_sub(self.started.elapsed())
    }
}

/// A rejection can arrive before successful headers on the other connections.
#[derive(Clone, Default)]
pub(crate) struct Accepted(Arc<AtomicUsize>);

impl Accepted {
    pub(crate) fn record(&self, concurrent: usize) {
        self.0.fetch_max(concurrent, Ordering::Relaxed);
    }

    fn peak(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }
}

struct OriginLimit {
    status: u16,
    retry: Delay,
    cap: usize,
    peak: Option<Accepted>,
}

impl OriginLimit {
    fn ceiling(&self) -> usize {
        self.peak
            .as_ref()
            .map_or(self.cap, |accepted| accepted.peak().clamp(1, self.cap))
    }

    fn expires_in(&self) -> Duration {
        self.retry.remaining_with(EXPIRY_WINDOW)
    }

    fn active(&self) -> bool {
        !self.expires_in().is_zero()
    }

    fn same_wave(&self) -> bool {
        let minimum = Duration::from_millis(FIRST_BACKOFF_MS);
        self.retry.started.elapsed() < self.retry.duration.max(minimum)
    }
}

#[derive(Default)]
pub(crate) struct Cooldowns(Mutex<HashMap<Origin, OriginLimit>>);

impl Cooldowns {
    fn limits(&self) -> std::sync::MutexGuard<'_, HashMap<Origin, OriginLimit>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn remaining(&self, origin: &Origin, grace: Duration) -> Option<(u16, Duration)> {
        let mut limits = self.limits();
        let limit = limits.get(origin)?;
        if !limit.active() {
            limits.remove(origin);
            return None;
        }
        let remaining = limit.retry.remaining_with(grace);
        (!remaining.is_zero()).then_some((limit.status, remaining))
    }

    pub(crate) fn cap(&self, origin: &Origin) -> usize {
        self.cap_with_expiry(origin)
            .map_or(usize::MAX, |(cap, _)| cap)
    }

    pub(crate) fn cap_with_expiry(&self, origin: &Origin) -> Option<(usize, Duration)> {
        let limits = self.limits();
        let limit = limits.get(origin)?;
        let remaining = limit.expires_in();
        (!remaining.is_zero()).then_some((limit.ceiling(), remaining))
    }

    pub(crate) fn observe(
        &self,
        origin: &Origin,
        error: &FetchError,
        attempts: &Attempts,
        active: usize,
        peak: Option<Accepted>,
    ) {
        let Some((status, hint)) = origin_throttle(error) else {
            return;
        };
        let mut duration = hint.unwrap_or_else(|| attempts.backoff(None).duration);
        // An empty 429 can beat the successful headers. If streams are
        // already open, also allow time for their resets to reach the
        // origin before sending another group at the confirmed width.
        if status == TOO_MANY_REQUESTS
            && active > 1
            && let Some(accepted) = &peak
        {
            let windows = 1 + u64::from(accepted.peak() > 0);
            duration = duration.max(Duration::from_millis(FIRST_BACKOFF_MS * windows));
        }
        let mut limits = self.limits();
        limits.retain(|_, limit| limit.active());
        // Many in-flight requests can be rejected together. Extend the wait
        // for a longer Retry-After, but cut the origin's concurrency only once.
        let (cap, peak) = match limits.get(origin) {
            Some(old) if old.retry.remaining() > duration => return,
            Some(old) if old.same_wave() => (old.cap, old.peak.clone()),
            Some(old) => (recovery_width(old.ceiling().min(active)), None),
            None if status == TOO_MANY_REQUESTS && peak.is_some() => {
                // A file or a host quota can stop halfway through a group.
                // The live peak already excludes rejections, including those
                // which arrived before the accepted headers.
                (active.saturating_sub(1).max(1), peak)
            }
            None => (recovery_width(active), None),
        };
        limits.insert(
            origin.clone(),
            OriginLimit {
                status,
                retry: Delay::new(duration),
                cap,
                peak,
            },
        );
    }
}

// Round down to a full ramp step. A 32-stream probe with two speculative
// requests in flight must not restart at 17 against a 16-stream origin.
fn recovery_width(active: usize) -> usize {
    let half = (active / 2).max(1);
    1 << half.ilog2()
}

pub(crate) fn origin_throttle(error: &FetchError) -> Option<(u16, Option<Duration>)> {
    let FetchError::HttpRetryable {
        status,
        retry_after,
    } = *error
    else {
        return None;
    };
    match status {
        TOO_MANY_REQUESTS => Some((status, retry_after)),
        SERVICE_UNAVAILABLE if retry_after.is_some() => Some((status, retry_after)),
        _ => None,
    }
}

pub(crate) fn cooldown_jitter() -> Duration {
    Duration::from_millis(fastrand::u64(1..=COOLDOWN_JITTER_MS))
}

#[derive(Default)]
pub(crate) struct Attempts {
    progress: std::sync::atomic::AtomicU64,
    recoveries: AtomicUsize,
    requests: AtomicUsize,
}

impl Attempts {
    pub(crate) fn reset(&self) {
        self.requests.store(0, Ordering::Relaxed);
        self.recoveries.store(0, Ordering::Relaxed);
        self.progress.store(0, Ordering::Relaxed);
    }
    pub(crate) fn progress(&self, bytes: u64) {
        if self.progress.fetch_add(bytes, Ordering::Relaxed) + bytes >= 1 << 20 {
            self.recoveries.store(0, Ordering::Relaxed);
        }
    }
    pub(crate) fn dispatch_recovery(&self) -> bool {
        self.progress.store(0, Ordering::Relaxed);
        self.recoveries
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |used| {
                (used < RECOVERIES).then_some(used + 1)
            })
            .is_ok()
    }

    pub(crate) fn can_recover(&self) -> bool {
        self.recoveries.load(Ordering::Relaxed) < RECOVERIES
    }

    pub(crate) fn backoff(&self, hint: Option<Duration>) -> Delay {
        Delay::new(backoff(self.recoveries.load(Ordering::Relaxed), hint))
    }

    pub(crate) fn record_request(&self) {
        self.requests.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn is_recovery(&self) -> bool {
        self.request_count() != 0
    }

    pub(crate) fn request_count(&self) -> usize {
        self.requests.load(Ordering::Relaxed)
    }
}

fn backoff(index: usize, hint: Option<Duration>) -> Duration {
    let window = FIRST_BACKOFF_MS << index.min(RECOVERIES - 1);
    let local = Duration::from_millis(fastrand::u64(1..=window));
    hint.map_or(local, |delay| {
        local.max(delay.saturating_add(cooldown_jitter()))
    })
}

pub(crate) struct WaitBudget(Duration);

impl Default for WaitBudget {
    fn default() -> Self {
        Self(WAIT_LIMIT)
    }
}

impl WaitBudget {
    pub(crate) fn allows(&self, delay: Duration) -> bool {
        delay <= self.0
    }

    pub(crate) async fn wait(&mut self, delay: Duration) {
        let started = Instant::now();
        tokio::time::sleep(delay).await;
        self.charge(started);
    }

    pub(crate) fn charge(&mut self, started: Instant) {
        self.0 = self.0.saturating_sub(started.elapsed());
    }
}

#[derive(Default)]
pub(crate) struct Requests {
    counts: Mutex<HashMap<String, usize>>,
    rescue: std::sync::atomic::AtomicBool,
}
impl Requests {
    pub(crate) fn begin_rescue(&self) {
        self.rescue.store(true, Ordering::Relaxed);
    }
    fn limit(&self) -> usize {
        // Keep the last request for rescue, including when progress resets recoveries.
        if self.rescue.load(Ordering::Relaxed) {
            12
        } else {
            11
        }
    }
    pub(crate) fn reserve(&self, url: &str) -> bool {
        let mut requests = self
            .counts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let count = requests.entry(url.to_owned()).or_default();
        if *count >= self.limit() {
            return false;
        }
        *count += 1;
        true
    }
    pub(crate) fn remaining(&self, url: &str) -> usize {
        let requests = self
            .counts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.limit() - requests.get(url).copied().unwrap_or_default()
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/retry.rs"]
mod tests;
