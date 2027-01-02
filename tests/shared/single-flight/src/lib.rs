// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::sync::Barrier;
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc;
use std::thread;

const WAIT: Duration = Duration::from_secs(10);

fn wait_for_coalesced(before: u64, joined: u64) {
    let deadline = Instant::now() + WAIT;
    while single_flight_count(SingleFlightEvent::CoalescedWait) < before + joined {
        assert!(Instant::now() < deadline, "waiters did not join the flight");
        thread::yield_now();
    }
}

fn counted_init(calls: &AtomicUsize, coalesced_before: u64) -> Result<Arc<usize>, String> {
    calls.fetch_add(1, Ordering::SeqCst);
    wait_for_coalesced(coalesced_before, 7);
    Ok(Arc::new(7_usize))
}

fn failing_init(
    started: &mpsc::Sender<()>,
    coalesced_before: u64,
) -> Result<Arc<usize>, &'static str> {
    started.send(()).expect("signal leader start");
    wait_for_coalesced(coalesced_before, 1);
    Err("leader failed")
}

fn panicking_init(started: &mpsc::Sender<()>, coalesced_before: u64) -> Result<Arc<usize>, String> {
    started.send(()).expect("signal leader start");
    wait_for_coalesced(coalesced_before, 1);
    panic!("leader panicked");
}

fn run_failing_leader(
    flight: &SingleFlight<&str, usize>,
    started: &mpsc::Sender<()>,
    coalesced_before: u64,
) -> Result<Arc<usize>, SingleFlightError<&'static str>> {
    flight.get_or_init("bundle", WAIT, || failing_init(started, coalesced_before))
}

fn run_panicking_leader(
    flight: &SingleFlight<&str, usize>,
    started: &mpsc::Sender<()>,
    coalesced_before: u64,
) -> Result<Arc<usize>, SingleFlightError<String>> {
    flight.get_or_init("bundle", WAIT, || panicking_init(started, coalesced_before))
}

fn blocking_init(
    started: &mpsc::Sender<()>,
    release: &mpsc::Receiver<()>,
) -> Result<Arc<usize>, String> {
    started.send(()).expect("signal leader start");
    release.recv().expect("release leader");
    Ok(Arc::new(13_usize))
}

#[test]
fn concurrent_callers_initialize_once_and_share_the_instance() {
    let flight = Arc::new(SingleFlight::<&str, usize>::new());
    let calls = Arc::new(AtomicUsize::new(0));
    let barrier = Arc::new(Barrier::new(9));
    let coalesced_before = single_flight_count(SingleFlightEvent::CoalescedWait);
    let mut handles = Vec::new();
    for _ in 0..8 {
        let flight = Arc::clone(&flight);
        let calls = Arc::clone(&calls);
        let barrier = Arc::clone(&barrier);
        handles.push(thread::spawn(move || {
            barrier.wait();
            flight.get_or_init("bundle", WAIT, || counted_init(&calls, coalesced_before))
        }));
    }
    barrier.wait();
    let mut values = Vec::new();
    for handle in handles {
        values.push(handle.join().expect("caller thread").expect("shared value"));
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(values.iter().all(|value| Arc::ptr_eq(value, &values[0])));
    let hit = flight
        .get_or_init("bundle", WAIT, || Ok::<_, String>(Arc::new(9_usize)))
        .expect("cached hit");
    assert!(Arc::ptr_eq(&hit, &values[0]));
}

#[test]
fn failure_is_not_cached_and_the_next_call_retries() {
    let flight = SingleFlight::<&str, usize>::new();
    let failed = flight.get_or_init("bundle", WAIT, || Err::<Arc<usize>, _>("boom"));
    assert!(matches!(failed, Err(SingleFlightError::Init("boom"))));
    assert_eq!(flight.entry_count(), 0);
    let value = flight
        .get_or_init("bundle", WAIT, || Ok::<_, String>(Arc::new(3_usize)))
        .expect("retry succeeds");
    assert_eq!(*value, 3);
}

#[test]
fn waiter_retries_once_after_the_leader_fails() {
    let flight = Arc::new(SingleFlight::<&str, usize>::new());
    let (started_tx, started_rx) = mpsc::channel::<()>();
    let coalesced_before = single_flight_count(SingleFlightEvent::CoalescedWait);
    let leader = {
        let flight = Arc::clone(&flight);
        thread::spawn(move || run_failing_leader(&flight, &started_tx, coalesced_before))
    };
    started_rx.recv().expect("leader started");
    let value = flight
        .get_or_init("bundle", WAIT, || Ok::<_, String>(Arc::new(5_usize)))
        .expect("waiter retry succeeds");
    assert_eq!(*value, 5);
    assert!(matches!(
        leader.join().expect("leader thread"),
        Err(SingleFlightError::Init("leader failed"))
    ));
}

#[test]
fn leader_panic_wakes_waiters_and_leaves_no_zombie_entry() {
    let flight = Arc::new(SingleFlight::<&str, usize>::new());
    let (started_tx, started_rx) = mpsc::channel::<()>();
    let coalesced_before = single_flight_count(SingleFlightEvent::CoalescedWait);
    let leader = {
        let flight = Arc::clone(&flight);
        thread::spawn(move || run_panicking_leader(&flight, &started_tx, coalesced_before))
    };
    started_rx.recv().expect("leader started");
    let value = flight
        .get_or_init("bundle", WAIT, || Ok::<_, String>(Arc::new(11_usize)))
        .expect("waiter retry after panic");
    assert_eq!(*value, 11);
    assert!(matches!(
        leader.join().expect("leader thread"),
        Err(SingleFlightError::LeaderPanicked)
    ));
}

#[test]
fn waiter_times_out_with_busy_fallback_instead_of_waiting_forever() {
    let flight = Arc::new(SingleFlight::<&str, usize>::new());
    let (started_tx, started_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let leader = {
        let flight = Arc::clone(&flight);
        thread::spawn(move || {
            flight.get_or_init("bundle", WAIT, || blocking_init(&started_tx, &release_rx))
        })
    };
    started_rx.recv().expect("leader started");
    let busy_before = single_flight_count(SingleFlightEvent::BusyFallback);
    let timed_out = flight.get_or_init("bundle", Duration::from_millis(50), || {
        Ok::<_, String>(Arc::new(17_usize))
    });
    assert!(matches!(timed_out, Err(SingleFlightError::WaitTimeout)));
    assert!(single_flight_count(SingleFlightEvent::BusyFallback) > busy_before);
    release_tx.send(()).expect("release leader");
    let value = leader.join().expect("leader thread").expect("leader value");
    assert_eq!(*value, 13);
}

#[test]
fn released_value_can_initialize_again_and_entries_do_not_accumulate() {
    let flight = SingleFlight::<usize, usize>::new();
    for key in 0..16_usize {
        let value = flight
            .get_or_init(key, WAIT, || Ok::<_, String>(Arc::new(key)))
            .expect("value");
        assert_eq!(*value, key);
    }
    assert_eq!(flight.entry_count(), 0);
    let calls = AtomicUsize::new(0);
    for _ in 0..2 {
        let value = flight
            .get_or_init(99_usize, WAIT, || {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok::<_, String>(Arc::new(99_usize))
            })
            .expect("reinitialized value");
        assert_eq!(*value, 99);
    }
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[test]
fn event_codes_are_unique_and_counts_are_reported() {
    let mut codes: Vec<&str> = SingleFlightEvent::ALL
        .iter()
        .map(|event| event.code())
        .collect();
    codes.sort_unstable();
    codes.dedup();
    assert_eq!(codes.len(), SingleFlightEvent::ALL.len());
    assert_eq!(single_flight_counts().len(), SingleFlightEvent::ALL.len());
    let miss_before = single_flight_count(SingleFlightEvent::Miss);
    let flight = SingleFlight::<&str, usize>::new();
    flight
        .get_or_init("counted", WAIT, || Ok::<_, String>(Arc::new(1_usize)))
        .expect("counted value");
    let reported = single_flight_counts()
        .into_iter()
        .find(|(event, _count)| *event == SingleFlightEvent::Miss)
        .map(|(_event, count)| count)
        .expect("miss count reported");
    assert!(reported > miss_before);
    assert_eq!(
        SingleFlightError::<String>::WaitTimeout.error_kind(),
        "wait_timeout"
    );
}

#[test]
fn oversized_timeout_does_not_panic_and_hits_still_work() {
    let flight = SingleFlight::<&str, usize>::new();
    let value = flight
        .get_or_init("bundle", Duration::MAX, || {
            Ok::<_, String>(Arc::new(19_usize))
        })
        .expect("oversized timeout value");
    assert_eq!(*value, 19);
    let hit = flight
        .get_or_init("bundle", Duration::MAX, || {
            Ok::<_, String>(Arc::new(23_usize))
        })
        .expect("oversized timeout hit");
    assert!(Arc::ptr_eq(&hit, &value));
}
