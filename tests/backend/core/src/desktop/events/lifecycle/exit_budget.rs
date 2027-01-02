// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const DEADLINE: Duration = Duration::from_secs(5);

#[test]
fn shutdown_cancels_an_in_flight_background_read_and_rejects_the_next_one() {
    let mut lifecycle = DesktopLifecycle::new().unwrap();
    let runtime = lifecycle.events().runtime();
    let (entered, running) = completion::channel();
    let (settled, receive) = completion::channel();
    let caller_runtime = lifecycle.events().download_center().runtime();
    let caller = thread::spawn(move || {
        let result = caller_runtime.wait_background(async move {
            entered.send(()).unwrap();
            std::future::pending::<()>().await;
        });
        settled.send(result).unwrap();
    });
    running.recv_timeout(DEADLINE).unwrap();
    let shutdown = lifecycle.begin_shutdown().unwrap();
    assert!(matches!(
        receive.recv_timeout(DEADLINE).unwrap(),
        Err(crate::desktop::BackgroundError::Closed)
    ));
    caller.join().unwrap();
    shutdown.join().unwrap();
    assert!(matches!(
        runtime.wait_background(async {}),
        Err(crate::desktop::BackgroundError::Closed)
    ));
}

#[test]
fn shutdown_reaps_workers_while_a_stalled_local_reader_keeps_its_runtime() {
    let mut lifecycle = DesktopLifecycle::new().unwrap();
    let runtime = lifecycle.events().runtime();
    let (entered, running) = completion::channel();
    let (release, blocked) = completion::channel();
    let (served, receive) = completion::channel();
    let confirm_runtime_is_running = async move { served.send(()).unwrap() };
    let caller = thread::spawn(move || {
        runtime.wait_local_background(async {
            entered.send(()).unwrap();
            blocked.recv_timeout(DEADLINE).unwrap();
            drop(runtime.spawn(confirm_runtime_is_running));
            receive.recv_timeout(DEADLINE).unwrap();
        })
    });
    running.recv_timeout(DEADLINE).unwrap();
    let (reaped, stopped) = completion::channel();
    let shutdown = lifecycle
        .shutdown_with(|_| {}, || (), move |()| reaped.send(()).unwrap())
        .unwrap();
    stopped.recv_timeout(DEADLINE).unwrap();
    shutdown.join().unwrap();
    release.send(()).unwrap();
    caller.join().unwrap().unwrap();
}

#[test]
fn shutdown_bounds_the_wait_for_a_stalled_reaper() {
    let (release, stalled) = completion::channel();
    let (completed, done) = completion::channel();
    let mut shutdown = DesktopShutdown::start(move || {
        stalled.recv().unwrap();
        completed.send(()).unwrap();
    });
    shutdown.deadline = Instant::now();
    assert_eq!(shutdown.join(), Err(completion::RecvTimeoutError::Timeout));
    release.send(()).unwrap();
    done.recv_timeout(DEADLINE).unwrap();
}

#[test]
fn shutdown_reaps_workers_even_with_a_blocked_runtime_thread() {
    let mut lifecycle = DesktopLifecycle::new().unwrap();
    let (entered, running) = completion::channel();
    let (release, blocked) = completion::channel();
    let task = lifecycle.events().runtime().spawn_blocking(move || {
        entered.send(()).unwrap();
        let _ = blocked.recv();
    });
    running.recv_timeout(DEADLINE).unwrap();
    let (reaped, stopped) = completion::channel();
    let shutdown = lifecycle
        .shutdown_with(|_| {}, || (), move |()| reaped.send(()).unwrap())
        .unwrap();
    let result = stopped.recv_timeout(DEADLINE);
    release.send(()).unwrap();
    result.unwrap();
    shutdown.join().unwrap();
    drop(task);
}
