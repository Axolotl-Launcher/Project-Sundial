// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
const A: &str = "https://example.org/a";
const B: &str = "https://example.org:443/b";
fn fail(book: &Book, status: u16) {
    book.record(
        A,
        Duration::ZERO,
        Some(&FetchError::HttpRetryable {
            status,
            retry_after: None,
        }),
    );
}
#[test]
fn circuit_tracks_origin_and_limits_probes() {
    let book = Arc::new(Book::default());
    for _ in 0..5 {
        fail(&book, 500);
    }
    assert!(matches!(book.snapshot(B).gate, Gate::Open(_)));
    assert_eq!(book.snapshot("https://example.org:444/a").gate, Gate::Ready);
    assert!(book.admit(B, false).is_none());
    book.probe_earliest(A);
    let one = book.admit(A, true).unwrap();
    assert!(book.admit(B, true).is_none());
    drop(one);
    let _two = [book.admit(A, false).unwrap(), book.admit(B, false).unwrap()];
    assert!(book.admit(A, false).is_none());
    fail(&book, 502);
    assert!(matches!(book.snapshot(A).gate,Gate::Open(t) if t>=Duration::from_secs(23)));
    book.probe_earliest(B);
    book.record(A, Duration::from_millis(5), None);
    assert_eq!(book.snapshot(A).gate, Gate::Ready);
}
#[test]
fn cooldown_and_missing_files_do_not_trip_integrity_gate() {
    let book = Book::default();
    for _ in 0..10 {
        fail(&book, 404);
        fail(&book, 429);
        book.record(
            A,
            Duration::ZERO,
            Some(&FetchError::HttpRetryable {
                status: 503,
                retry_after: Some(Duration::ZERO),
            }),
        );
    }
    assert_eq!(book.snapshot(A).failure_rate, 0.0);
    book.observe(A, Observation::IntegrityMismatch);
    assert_eq!(book.snapshot(A).gate, Gate::Ready);
    book.observe(B, Observation::IntegrityMismatch);
    assert!(matches!(book.snapshot(A).gate,Gate::Open(t) if t.as_secs()==599));
}
#[test]
fn decay_and_recovery_require_a_stable_window() {
    let mut e = Entry::default();
    let mut now = Instant::now();
    for _ in 0..7 {
        e.update(now, Some(Duration::from_millis(200)));
    }
    for _ in 0..3 {
        e.update(now, None);
    }
    assert!(e.degraded(now));
    now += Duration::from_secs(240);
    for _ in 0..3 {
        e.update(now, Some(Duration::from_secs(4)));
    }
    assert!(e.degraded(now));
    assert!(!e.degraded(now + Duration::from_secs(30)));
}
#[test]
fn successful_transfers_stay_ready_despite_jitter_and_low_throughput() {
    let book = Book::default();
    for ms in [4200, 30, 300, 15, 20, 1200, 35, 25, 10, 200] {
        book.record(A, Duration::from_millis(ms), None);
        book.observe(
            A,
            Observation::Throughput {
                bytes: 8192,
                active: Duration::from_secs(1),
            },
        );
        assert!(!book.snapshot(A).degraded);
    }
    let sample = book.recent(Instant::now()).pop().unwrap();
    assert_eq!(sample.gate, Gate::Ready);
    assert!(!sample.degraded);
    assert_eq!(sample.bytes_per_second, Some(8192));
}
#[test]
fn file_ranking_can_favor_throughput_over_connection_latency() {
    let book = Book::default();
    let fast_body = "https://alternate.test/pack";
    let mirrors = crate::mirrors::Mirrors::default();
    let first = |size| {
        mirrors.candidates(
            &book,
            &[A, fast_body],
            axlauncher_network_spi::FetchKind::File,
            Some(size),
        )[0]
        .url
        .clone()
    };
    book.record(A, Duration::from_millis(10), None);
    book.record(fast_body, Duration::from_millis(350), None);
    assert_eq!(first(32 << 20), A);
    for (url, bytes) in [(A, 1 << 20), (fast_body, 15 << 20)] {
        book.observe(
            url,
            Observation::Throughput {
                bytes,
                active: Duration::from_secs(1),
            },
        );
    }
    assert_eq!(first(32 << 20), fast_body);
    assert_eq!(first(4096), A);
    assert!(!book.snapshot(A).degraded);
}

#[test]
fn throughput_excludes_short_samples() {
    let book = Book::default();
    book.observe(
        A,
        Observation::Throughput {
            bytes: 42,
            active: Duration::from_millis(20),
        },
    );
    assert!(book.snapshot(B).estimate.bytes_per_second.is_none());
    book.observe(
        A,
        Observation::Throughput {
            bytes: 1024,
            active: Duration::from_secs(1),
        },
    );
    assert_eq!(book.snapshot(B).estimate.bytes_per_second, Some(1024.0));
}

#[test]
fn source_samples_skip_unobserved_and_stale_hosts_without_admitting_probes() {
    let book = Book::default();
    book.snapshot(A);
    assert!(book.recent(Instant::now()).is_empty());
    book.record(A, Duration::from_millis(35), None);
    book.observe(
        B,
        Observation::Throughput {
            bytes: 123456,
            active: Duration::from_secs(1),
        },
    );
    let now = Instant::now();
    let samples = book.recent(now);
    assert_eq!(samples.len(), 1);
    assert_eq!(samples[0].latency, Some(Duration::from_millis(35)));
    assert_eq!(samples[0].bytes_per_second, Some(123456));
    assert!(book.recent(now + Duration::from_secs(61)).is_empty());
    assert_eq!(
        book.snapshot(A).estimate.ttfb,
        Some(Duration::from_millis(35))
    );
}

#[test]
fn first_body_is_visible_without_settling_health_until_eof() {
    let book = Arc::new(Book::default());
    let latency = Duration::from_millis(12);
    let body = TrackedBody::new(None::<bytes::Bytes>, book.admit(A, false).unwrap(), latency);
    let later = Instant::now() + Duration::from_secs(61);
    let samples = book.recent(later);
    assert_eq!(samples[0].latency, Some(latency));
    assert_eq!(samples[0].name, SourceName::Other);
    drop(body);
    assert!(book.recent(later).is_empty());
    assert!(book.snapshot(A).estimate.ttfb.is_none());
}

#[test]
fn rate_freshness_is_independent_of_health_decay() {
    let mut entry = Entry::default();
    let now = Instant::now();
    entry.update(now, None);
    let later = now + Duration::from_secs(75);
    entry.observe(
        later,
        Observation::Throughput {
            bytes: 500000,
            active: Duration::from_secs(1),
        },
    );
    assert_eq!(entry.seen, Some(later));
    assert_eq!(entry.updated, Some(now));
    assert_eq!(
        entry
            .sample(
                &Url::parse("https://media.forgecdn.net").unwrap().origin(),
                later
            )
            .unwrap()
            .1
            .name,
        SourceName::CurseForge
    );
}

#[test]
fn outer_timeouts_open_the_circuit_even_before_the_network_deadline() {
    let book = Book::default();
    for _ in 0..5 {
        book.observe(A, Observation::AttemptTimeout(0));
    }
    assert!(matches!(book.snapshot(B).gate, Gate::Open(_)));
}

const ASSET: &str = "https://resources.download.minecraft.net/ab/hash";

#[test]
fn losing_races_changes_cost_without_counting_failures() {
    let book = Book::default();
    for _ in 0..3 {
        book.record(ASSET, Duration::from_millis(200), None);
    }
    let cost = book.snapshot(ASSET).cost(Some(1));
    for _ in 0..20 {
        book.observe(ASSET, Observation::LostRace);
    }
    let snapshot = book.snapshot(ASSET);
    assert_eq!(snapshot.gate, Gate::Ready);
    assert_eq!(snapshot.failure_rate, 0.);
    assert!(snapshot.cost(Some(1)) > cost);
}

#[test]
fn warm_asset_failure_burst_requires_confirmation_before_backoff() {
    let book = Book::default();
    book.record(ASSET, Duration::from_millis(10), None);
    for _ in 0..5 {
        book.observe(ASSET, Observation::AttemptTimeout(0));
    }
    assert_eq!(book.snapshot(ASSET).gate, Gate::Probe);
    book.observe(ASSET, Observation::LostRace);
    assert_eq!(book.snapshot(ASSET).gate, Gate::Probe);
    book.observe(ASSET, Observation::AttemptTimeout(1));
    assert!(
        matches!(book.snapshot(ASSET).gate,Gate::Open(t) if (2.3..=3.6).contains(&t.as_secs_f64()))
    );
}

#[test]
fn a_multiplexed_reset_cannot_settle_the_next_asset_probe() {
    let book = Arc::new(Book::default());
    book.record(ASSET, Duration::from_millis(40), None);
    let streams: Vec<_> = (0..12).map(|_| book.admit(ASSET, false).unwrap()).collect();
    let reset = FetchError::Transport {
        kind: axlauncher_network_spi::TransportFailure::Reset,
        detail: "connection closed".into(),
    };
    for stream in &streams {
        stream.record(Duration::ZERO, Some(&reset));
    }
    assert_eq!(book.snapshot(ASSET).gate, Gate::Probe);
    streams[0].record(Duration::ZERO, None);
    assert_eq!(book.snapshot(ASSET).gate, Gate::Probe);
    let probe = book.admit(ASSET, false).unwrap();
    probe.record(Duration::from_millis(20), None);
    book.observe(ASSET, Observation::AttemptTimeout(probe.generation()));
    assert_eq!(book.snapshot(ASSET).gate, Gate::Ready);
    assert_eq!(book.snapshot(ASSET).failure_rate, 0.);
}
