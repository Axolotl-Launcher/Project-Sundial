// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Duration, Instant, Ramp, Schedule, Segments};

const MIB: u64 = 1024 * 1024;

fn ramp(total: u64, max: usize) -> Ramp {
    let start = Instant::now();
    Ramp {
        max,
        staged: true,
        width: 8,
        start,
        next: Some(start + Duration::from_millis(300)),
        left: total,
        measured: start,
        startup: None,
        baseline: None,
        opening: None,
    }
}

fn update(ramp: &mut Ramp, ms: u64, moved: u64) -> usize {
    let at = ramp.start + Duration::from_millis(ms);
    let mut work = Schedule::missing(ramp.left, &[[0, moved]]);
    ramp.width(&mut work, &Segments::new(512 * 1024), at, None)
}

#[test]
fn handshake_cost_limits_a_burst_with_little_remaining_work() {
    let mut short = ramp(16 * MIB, 32);
    assert_eq!(update(&mut short, 900, MIB / 4), 8);
    assert_eq!(update(&mut short, 1200, MIB * 3 / 2), 8);
    assert!(short.next.is_none());

    let mut long = ramp(64 * MIB, 64);
    assert_eq!(update(&mut long, 900, MIB / 4), 8);
    assert_eq!(update(&mut long, 1200, MIB * 3 / 2), 16);
    assert_eq!(update(&mut long, 3000, 12 * MIB), 32);
    assert_eq!(update(&mut long, 4799, 0), 32);
    assert_eq!(update(&mut long, 4800, 20 * MIB), 64);
}

#[test]
fn a_slow_link_has_to_benefit_from_the_probe_before_growing_again() {
    for (moved, expected) in [(MIB, 8), (MIB * 7 / 5, 16), (3 * MIB, 32)] {
        let mut policy = ramp(24 * MIB, 32);
        assert_eq!(update(&mut policy, 1800, MIB / 4), 8);
        assert_eq!(update(&mut policy, 4200, MIB), 16);
        assert_eq!(update(&mut policy, 7199, 0), 16);
        assert_eq!(update(&mut policy, 7200, moved), expected);
        assert!(policy.next.is_none());
    }
}

#[test]
fn no_growth_during_a_stall_or_above_a_custom_limit() {
    let mut stalled = ramp(16 * MIB, 32);
    assert_eq!(update(&mut stalled, 1800, 0), 8);
    assert_eq!(update(&mut stalled, 4200, 0), 8);
    assert!(stalled.next.is_none());

    let mut capped = ramp(24 * MIB, 10);
    assert_eq!(update(&mut capped, 1800, MIB / 4), 8);
    assert_eq!(update(&mut capped, 4200, MIB), 10);
    assert_eq!(update(&mut capped, 7200, 3 * MIB), 10);
}

#[test]
fn the_same_total_rate_expands_faster_when_each_connection_looks_capped() {
    let decide = |steady| {
        let mut policy = ramp(20 * MIB, 32);
        policy.left = 18 * MIB;
        policy.startup = Some((Duration::from_millis(900), policy.left));
        let mut work = Schedule::stripes(15 * MIB, 24);
        policy.expand(
            &mut work,
            3.5 * MIB as f64,
            steady,
            policy.start + Duration::from_millis(1500),
        );
        assert_eq!(work.unwritten(), 15 * MIB);
        policy.width
    };
    assert_eq!(decide(true), 32);
    assert_eq!(decide(false), 8);
}

#[test]
fn fast_nearby_nodes_can_reuse_connections_without_a_large_second_wave() {
    let mut policy = ramp(24 * MIB, 32);
    assert_eq!(update(&mut policy, 300, MIB / 8), 8);
    assert_eq!(update(&mut policy, 600, 4 * MIB), 12);
    assert!(policy.next.is_none());
}

#[test]
fn a_live_speed_cap_freezes_expansion_and_discards_the_probed_rate() {
    let mut policy = ramp(24 * MIB, 32);
    assert_eq!(update(&mut policy, 1800, MIB / 4), 8);
    assert_eq!(update(&mut policy, 4200, MIB), 16);
    let mut work = Schedule::stripes(18 * MIB, 20);
    let segments = Segments::new(512 * 1024);
    let at = policy.start + Duration::from_millis(7200);
    assert_eq!(policy.width(&mut work, &segments, at, Some(4)), 4);
    assert!(policy.baseline.is_none());
    assert_eq!(policy.width(&mut work, &segments, at, None), 16);
    assert_eq!(policy.left, 18 * MIB);
}

#[test]
fn a_late_first_byte_still_gets_short_samples_through_startup() {
    let mut policy = ramp(28 * MIB, 32);
    assert_eq!(update(&mut policy, 1200, MIB / 8), 8);
    assert_eq!(update(&mut policy, 1500, MIB / 8), 8);
    assert_eq!(update(&mut policy, 1800, MIB / 3), 8);
    assert_eq!(update(&mut policy, 2100, MIB * 3 / 2), 32);
}

#[test]
fn a_per_stream_cap_probes_thirty_two_before_opening_all_sixty_four() {
    let mut policy = ramp(64 * MIB, 64);
    policy.startup = Some((Duration::from_millis(900), policy.left));
    let mut work = Schedule::stripes(64 * MIB, 64);
    let decision = policy.start + Duration::from_millis(1500);
    policy.expand(&mut work, 2. * MIB as f64, true, decision);
    assert_eq!(policy.width, 32);
    assert_eq!(policy.next, Some(decision + Duration::from_millis(1800)));
    assert_eq!(
        policy.finish_probe(
            &mut work,
            decision + Duration::from_millis(1800),
            4. * MIB as f64,
            policy.baseline.unwrap()
        ),
        64
    );
}

#[test]
fn late_synchronized_bursts_on_a_slow_shared_link_require_a_measured_gain() {
    let mut policy = ramp(24 * MIB, 32);
    let mut running = Segments::new(MIB / 2);
    for _ in 0..8 {
        let segment = running.start(
            axlauncher_network_spi::ByteRange { start: 0, end: MIB },
            false,
        );
        segment.record_written_for_test(MIB / 8);
    }
    let mut work = Schedule::stripes(16 * MIB, 16);
    policy.left -= MIB / 2;
    policy.measured = policy.start + Duration::from_millis(1800);
    let at = policy.measured + Duration::from_millis(300);
    assert_eq!(policy.width(&mut work, &running, at, None), 16);
    assert_eq!(policy.next, Some(at + Duration::from_secs(3)));
    assert_eq!(update(&mut policy, 5100, 4 * MIB), 8);
}

#[test]
fn sustained_measurement_recognizes_a_stream_cap_despite_one_bursty_sample() {
    let mut policy = ramp(20 * MIB, 32);
    let mut running = Segments::new(MIB / 2);
    let active: Vec<_> = (0..8)
        .map(|_| {
            running.start(
                axlauncher_network_spi::ByteRange { start: 0, end: MIB },
                false,
            )
        })
        .collect();
    let mut work = Schedule::stripes(12 * MIB, 24);
    for (ms, kib, expected) in [(1200, 16, 8), (1500, 32, 8), (1800, 80, 8), (2100, 96, 32)] {
        for segment in &active {
            segment.record_written_for_test(kib * 1024);
        }
        let at = policy.start + Duration::from_millis(ms);
        assert_eq!(policy.width(&mut work, &running, at, None), expected);
    }
    assert!(policy.next.is_none());
}

#[test]
fn one_fast_burst_after_a_quiet_period_does_not_open_the_full_window() {
    let mut policy = ramp(25 * MIB, 32);
    assert_eq!(update(&mut policy, 1200, MIB / 8), 8);
    assert_eq!(update(&mut policy, 1500, MIB / 8), 8);
    assert_eq!(update(&mut policy, 1800, MIB / 6), 8);
    assert_eq!(update(&mut policy, 2100, MIB * 2 / 3), 8);
    assert!(policy.next.is_some());
}

#[test]
fn uneven_streams_on_a_slow_link_reuse_warm_connections() {
    let mut policy = ramp(32 * MIB, 32);
    policy.startup = Some((Duration::from_millis(1200), policy.left - MIB / 8));
    let mut running = Segments::new(MIB / 2);
    for (index, kib) in [127, 143, 143, 143, 143, 143, 159, 255]
        .into_iter()
        .enumerate()
    {
        let start = (index as u64 + 24) * MIB;
        running
            .start(
                axlauncher_network_spi::ByteRange {
                    start,
                    end: start + MIB,
                },
                true,
            )
            .record_written_for_test(start + kib * 1024);
    }
    let mut work = Schedule::stripes(24 * MIB, 24);
    let now = policy.start + Duration::from_millis(4200);
    assert_eq!(policy.width(&mut work, &running, now, None), 8);
    assert!(policy.next.is_none());
    assert_eq!(work.unwritten(), 24 * MIB);
    assert_eq!(std::iter::from_fn(|| work.next()).count(), 8);
}

#[test]
fn a_failed_probe_also_reduces_the_number_of_remaining_requests() {
    let mut policy = ramp(64 * MIB, 64);
    let decision = policy.start + Duration::from_millis(1200);
    policy.probe(decision, 6. * MIB as f64, Duration::from_secs(3), 16);
    policy.measured = decision;
    let now = decision + Duration::from_secs(3);
    let mut work = Schedule::stripes(48 * MIB, 48);
    let running = Segments::new(MIB / 2);
    assert_eq!(policy.width(&mut work, &running, now, None), 8);
    assert_eq!(work.unwritten(), 48 * MIB);
    assert_eq!(std::iter::from_fn(|| work.next()).count(), 8);
}

#[test]
fn a_preopened_stripe_does_not_distort_the_peer_sample() {
    let total = 32 * MIB;
    let mut ramp = ramp(total, 32);
    let mut work = Schedule::stripes(total, 32);
    let mut active = Segments::new(512 * 1024);
    let streams: Vec<_> = (0..8)
        .map(|i| {
            let part = work.next().unwrap().interval();
            (active.start(part, i == 0), part.start)
        })
        .collect();
    let mut sample = |ms, progress: [u64; 8]| {
        for ((stream, start), kib) in streams.iter().zip(progress).filter(|(_, kib)| *kib > 0) {
            stream.record_written_for_test(start + kib * 1024);
        }
        let at = ramp.start + Duration::from_millis(ms);
        ramp.width(&mut work, &active, at, None)
    };
    assert_eq!(sample(300, [96, 0, 0, 0, 0, 0, 0, 0]), 8);
    assert_eq!(sample(900, [288, 192, 64, 64, 64, 64, 64, 64]), 8);
    assert_eq!(sample(1200, [368, 264, 128, 128, 128, 128, 128, 128]), 32);
    assert_eq!(ramp.startup.unwrap().0, Duration::from_millis(900));
}
