// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Attempts, Cooldowns, Duration, FetchError};

#[tokio::test(start_paused = true)]
async fn repeated_throttles_in_one_wave_affect_only_the_busy_origin() {
    let limits = Cooldowns::default();
    let attempts = Attempts::default();
    let one = url::Url::parse("https://one.invalid/a").unwrap().origin();
    let two = url::Url::parse("https://two.invalid/b").unwrap().origin();
    let pressure = FetchError::HttpRetryable {
        status: 429,
        retry_after: Some(Duration::from_secs(1)),
    };
    for _ in 0..32 {
        limits.observe(&one, &pressure, &attempts, 64, None);
    }
    assert_eq!(limits.cap(&one), 32);
    assert_eq!(limits.cap(&two), usize::MAX);
    tokio::time::advance(Duration::from_secs(2)).await;
    limits.observe(&one, &pressure, &attempts, 32, None);
    assert_eq!(limits.cap(&one), 16);
    tokio::time::advance(Duration::from_secs(32)).await;
    assert_eq!(limits.cap(&one), usize::MAX);
}

#[tokio::test(start_paused = true)]
async fn permanent_or_unrelated_errors_do_not_cut_the_host_budget() {
    let origin = url::Url::parse("https://one.invalid/a").unwrap().origin();
    let limits = Cooldowns::default();
    let attempts = Attempts::default();
    limits.observe(
        &origin,
        &FetchError::HttpRetryable {
            status: 503,
            retry_after: None,
        },
        &attempts,
        64,
        None,
    );
    limits.observe(
        &origin,
        &FetchError::HttpRetryable {
            status: 500,
            retry_after: None,
        },
        &attempts,
        64,
        None,
    );
    assert_eq!(limits.cap(&origin), usize::MAX);
    limits.observe(
        &origin,
        &FetchError::HttpRetryable {
            status: 503,
            retry_after: Some(Duration::from_secs(2)),
        },
        &attempts,
        1,
        None,
    );
    assert_eq!(limits.cap(&origin), 1);
}

#[tokio::test(start_paused = true)]
async fn overlapping_limits_keep_the_longest_wait_and_cut_once() {
    let origin = url::Url::parse("https://one.invalid/a").unwrap().origin();
    let limits = Cooldowns::default();
    let attempts = Attempts::default();
    let observe = |status, seconds| {
        limits.observe(
            &origin,
            &FetchError::HttpRetryable {
                status,
                retry_after: Some(Duration::from_secs(seconds)),
            },
            &attempts,
            32,
            None,
        );
    };
    observe(429, 1);
    observe(503, 10);
    observe(429, 2);
    tokio::time::advance(Duration::from_secs(4)).await;
    assert_eq!(
        limits.remaining(&origin, Duration::ZERO),
        Some((503, Duration::from_secs(6)))
    );
    assert_eq!(limits.cap(&origin), 16);
    tokio::time::advance(Duration::from_secs(30)).await;
    assert_eq!(limits.remaining(&origin, Duration::ZERO), None);
    assert_eq!(limits.cap(&origin), 16);
    tokio::time::advance(Duration::from_secs(6)).await;
    assert_eq!(limits.cap(&origin), usize::MAX);
}

#[test]
fn extra_requests_in_flight_cannot_inflate_the_recovery_window() {
    let limits = Cooldowns::default();
    let attempts = Attempts::default();
    let origin = url::Url::parse("https://one.invalid/a").unwrap().origin();
    let pressure = FetchError::HttpRetryable {
        status: 429,
        retry_after: Some(Duration::from_secs(1)),
    };
    limits.observe(&origin, &pressure, &attempts, 34, None);
    assert_eq!(limits.cap(&origin), 16);
}

#[tokio::test(start_paused = true)]
async fn late_headers_refine_a_probe_but_cannot_override_further_throttling() {
    let origin = url::Url::parse("https://files.invalid/a").unwrap().origin();
    let limits = Cooldowns::default();
    let accepted = super::Accepted::default();
    let attempts = Attempts::default();
    let error = FetchError::HttpRetryable {
        status: 429,
        retry_after: Some(Duration::from_secs(1)),
    };
    let reject = || limits.observe(&origin, &error, &attempts, 9, Some(accepted.clone()));
    accepted.record(3);
    reject();
    assert_eq!(limits.cap(&origin), 3);
    accepted.record(8);
    assert_eq!(limits.cap(&origin), 8);
    reject();
    assert_eq!(limits.cap(&origin), 8);
    tokio::time::advance(Duration::from_secs(2)).await;
    reject();
    accepted.record(16);
    assert_eq!(limits.cap(&origin), 4);
}

#[tokio::test(start_paused = true)]
async fn partial_probe_capacity_excludes_the_rejection_and_stale_peaks() {
    let origin = url::Url::parse("https://files.invalid/a").unwrap().origin();
    let limits = Cooldowns::default();
    let accepted = super::Accepted::default();
    accepted.record(9);
    limits.observe(
        &origin,
        &FetchError::HttpRetryable {
            status: 429,
            retry_after: Some(Duration::from_secs(1)),
        },
        &Attempts::default(),
        13,
        Some(accepted.clone()),
    );
    assert_eq!(limits.cap(&origin), 9);
    accepted.record(12);
    assert_eq!(limits.cap(&origin), 12);
    accepted.record(20);
    assert_eq!(limits.cap(&origin), 12);
}

#[tokio::test(start_paused = true)]
async fn only_concurrent_probes_need_time_to_drain_after_an_immediate_retry() {
    let origin = url::Url::parse("https://files.invalid/a").unwrap().origin();
    let limits = Cooldowns::default();
    let attempts = Attempts::default();
    let observe = |active, wait| {
        limits.observe(
            &origin,
            &FetchError::HttpRetryable {
                status: 429,
                retry_after: Some(wait),
            },
            &attempts,
            active,
            Some(super::Accepted::default()),
        );
    };
    observe(1, Duration::ZERO);
    assert_eq!(limits.remaining(&origin, Duration::ZERO), None);
    tokio::time::advance(Duration::from_secs(31)).await;
    observe(5, Duration::ZERO);
    assert_eq!(
        limits.remaining(&origin, Duration::ZERO),
        Some((429, Duration::from_millis(500)))
    );
    observe(5, Duration::from_secs(3));
    assert_eq!(
        limits.remaining(&origin, Duration::ZERO),
        Some((429, Duration::from_secs(3)))
    );
}
