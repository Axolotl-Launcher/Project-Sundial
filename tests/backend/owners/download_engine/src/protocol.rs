// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::protocol::*;
use std::num::{NonZeroU64, NonZeroUsize};
use std::time::Duration;

#[test]
fn profile_and_range_constants_match_the_protocol() {
    assert_eq!(QUICK_OPEN, Duration::from_millis(450));
    assert_eq!(MEDIUM, 4 * 1024 * 1024);
    assert_eq!(LARGE, 8 * 1024 * 1024);
    assert_eq!(
        DEFAULT_BUFFER_BUDGET,
        NonZeroUsize::new(16 * 1024 * 1024).unwrap()
    );
    assert_eq!(DEFAULT_MIN_SPLIT, NonZeroU64::new(512 * 1024).unwrap());
    assert_eq!(RANGE_THRESHOLD, 1024 * 1024 + 1);
    assert_eq!(INITIAL, 8);
    assert_eq!(TRIAL, 16);
    assert_eq!(SAMPLE, Duration::from_millis(300));
    assert_eq!(MIN_PEERS, 6);
    assert_eq!(SEGMENT_TIME, Duration::from_secs(2));
}

#[test]
fn startup_constants_match_the_protocol() {
    assert_eq!(GROUP, 5);
    assert_eq!(QUICK, 8);
    assert_eq!(KIB, 1024);
    assert_eq!(PAIR_MIN, 48 * 1024);
    assert_eq!(BURST, 320 * 1024);
    assert_eq!(FOURTH_SAMPLE, Duration::from_millis(1200));
    assert_eq!(INTERVAL, Duration::from_millis(900));
}

#[test]
fn resource_resume_and_retry_constants_match_the_protocol() {
    assert_eq!(BUFFER_BYTES, 64 * 1024);
    assert_eq!(CHECKPOINT_BYTES, 4 * 1024 * 1024);
    assert_eq!(CHECKPOINT_TIME, Duration::from_secs(2));
    assert_eq!(RECOVERIES, 3);
    assert_eq!(FIRST_BACKOFF_MS, 500);
    assert_eq!(COOLDOWN_JITTER_MS, 100);
    assert_eq!(WAIT_LIMIT, Duration::from_secs(30));
}

#[test]
fn opening_and_watch_constants_match_the_protocol() {
    assert_eq!(FIRST, 5);
    assert_eq!(SECOND, 9);
    assert_eq!(PROBES, 4);
    assert_eq!(INITIAL_HANDSHAKES, 3);
    assert_eq!(HANDSHAKES, 10);
    assert_eq!(MIN_SAMPLES, 4);
    assert_eq!(TICK, Duration::from_millis(250));
    assert_eq!(WINDOW, Duration::from_secs(3));
}

#[test]
fn window_constants_match_the_protocol() {
    assert_eq!(WINDOW_INITIAL, 32);
    assert_eq!(ASSET_FLOOR, 64);
    assert_eq!(FREEZE_BYTES_PER_SLOT, 256 * 1024);
    assert_eq!(FREEZE_MIN, 4);
    assert_eq!(FREEZE_MAX, 64);
    assert_eq!(ASSET_TINY_INTERVAL, Duration::from_millis(250));
    assert_eq!(TINY_COMPLETION_THRESHOLD, 32);
    assert_eq!(EVALUATION_INTERVAL, Duration::from_secs(1));
    assert_eq!(FAILURE_MIN, 3);
    assert_eq!(FAILURE_DIVISOR, 20);
    assert_eq!(SHRINK_NUMERATOR, 7);
    assert_eq!(SHRINK_DENOMINATOR, 10);
    assert_eq!(SHRINK_FLOOR, 8);
    assert_eq!(SHRINK_HOLD, Duration::from_secs(3));
    assert_eq!(GROWTH_THRESHOLD, 1.20);
    assert_eq!(REVERT_THRESHOLD, 1.05);
    assert_eq!(REVERT_HOLD, Duration::from_secs(5));
    assert_eq!(GROWTH_DIVISOR, 8);
    assert_eq!(GROWTH_MIN_STEP, 4);
    assert_eq!(BATCH_EXPAND_DIVISOR, 2);
    assert_eq!(TINY_SHARE_FACTOR, 2);
    assert_eq!(BUSY_NUMERATOR, 9);
    assert_eq!(BUSY_DENOMINATOR, 10);
}
