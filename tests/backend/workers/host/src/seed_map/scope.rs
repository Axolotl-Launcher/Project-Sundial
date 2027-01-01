// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn counts_queries_once_including_dropped_searches_and_invalid_input() {
    let metrics = Metrics::default();
    let start = || QueryScope::with_metrics("seed_map.nearby", metrics.clone());
    let first = start();
    let second = start();
    assert_ne!(first.trace.trace_id, second.trace.trace_id);
    let (child, request) = first.begin_request();
    assert_eq!(child.trace_id, first.trace.trace_id);
    assert_eq!(child.parent_span_id, Some(first.trace.span_id));
    request.success();
    assert_eq!(metrics.gauge(metric::SEED_MAP_ACTIVE).get(), 2);
    drop(first);
    second.success();
    start().reject("invalid_input");
    start().fail("worker_unavailable");
    assert_eq!(metrics.gauge(metric::SEED_MAP_ACTIVE).get(), 0);
    assert_eq!(metrics.counter(metric::SEED_MAP_REQUESTS).get(), 4);
    for name in [
        metric::SEED_MAP_SUCCESSES,
        metric::SEED_MAP_FAILURES,
        metric::SEED_MAP_CANCELLED,
        metric::SEED_MAP_REJECTED,
    ] {
        assert_eq!(metrics.counter(name).get(), 1, "{name}");
    }
    assert_eq!(
        metrics
            .histogram(metric::SEED_MAP_DURATION)
            .snapshot()
            .count,
        4
    );
}
