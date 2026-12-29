// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Keep the operation identity private to the worker host. The owner can
//! group several calls, including local results, under one cancellation scope.

use axlauncher_observability::{Metrics, OperationGuard, Outcome, TraceContext, metric};

/// One logical query, which may include multiple native requests.
pub struct QueryScope {
    trace: TraceContext,
    guard: Option<OperationGuard>,
    metrics: Metrics,
}

impl QueryScope {
    pub fn start(name: &'static str) -> Self {
        Self::with_metrics(name, Metrics::global())
    }

    fn with_metrics(name: &'static str, metrics: Metrics) -> Self {
        let trace = TraceContext::root();
        metrics.counter(metric::SEED_MAP_REQUESTS).inc();
        metrics.gauge(metric::SEED_MAP_ACTIVE).add(1);
        Self {
            trace,
            guard: Some(OperationGuard::new(name, trace)),
            metrics,
        }
    }

    /// Native calls share the logical query's trace but finish independently.
    pub(super) fn begin_request(&self) -> (TraceContext, OperationGuard) {
        let child = self.trace.child();
        let guard = OperationGuard::new("seed_map.worker", child).cancellable();
        (child, guard)
    }

    pub fn success(mut self) {
        self.complete(Outcome::Success, None);
    }

    pub fn reject(mut self, kind: &'static str) {
        self.complete(Outcome::Rejected, Some(kind));
    }

    pub fn fail(mut self, kind: &'static str) {
        self.complete(Outcome::Failure, Some(kind));
    }

    fn complete(&mut self, outcome: Outcome, error: Option<&'static str>) {
        let Some(guard) = self.guard.take() else {
            return;
        };
        if let Some(error) = error {
            guard.record_error(error);
        }
        let counter = match outcome {
            Outcome::Success => metric::SEED_MAP_SUCCESSES,
            Outcome::Rejected => metric::SEED_MAP_REJECTED,
            Outcome::Cancelled => metric::SEED_MAP_CANCELLED,
            _ => metric::SEED_MAP_FAILURES,
        };
        self.metrics.counter(counter).inc();
        self.metrics.gauge(metric::SEED_MAP_ACTIVE).add(-1);
        self.metrics
            .histogram(metric::SEED_MAP_DURATION)
            .observe(guard.elapsed());
        guard.finish(outcome);
    }
}

impl Drop for QueryScope {
    fn drop(&mut self) {
        let outcome = if std::thread::panicking() {
            Outcome::Panic
        } else {
            Outcome::Cancelled
        };
        self.complete(outcome, None);
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/workers/host/src/seed_map/scope.rs"]
mod tests;
