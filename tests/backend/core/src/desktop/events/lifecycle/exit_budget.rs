// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

const DEADLINE: Duration = Duration::from_secs(5);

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
    let task = lifecycle.events().runtime().0.spawn_blocking(move || {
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
