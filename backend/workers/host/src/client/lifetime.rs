use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::Event;
use crate::process::Process;

use super::{Running, State, WriteFrame};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const STOP_TIMEOUT: Duration = Duration::from_secs(5);
const CLEANUP_TIMEOUT: Duration = Duration::from_secs(1);
const DIAGNOSTICS_TIMEOUT: Duration = Duration::from_secs(1);
const WAIT_INTERVAL: Duration = Duration::from_millis(20);

impl<Reply> Running<Reply> {
    pub(super) fn reap(
        &self,
        mut process: Process,
        scratch: tempfile::TempDir,
        closed: &AtomicBool,
    ) {
        self.wait_process(&mut process, closed);
        if !self.diagnostics.wait(DIAGNOSTICS_TIMEOUT) {
            tracing::warn!(
                target: "axlauncher_worker::stderr",
                worker_kind = ?self.kind,
                worker_pid = self.pid,
                "embedded worker diagnostics did not close before the drain timeout"
            );
        }
        let cleanup = scratch.close();
        let result = cleanup.map_err(|error| error.to_string());
        let clean = result.is_ok();
        drop(process);
        *self.reaped.lock().expect("worker reaper") = Some(result);
        self.exited.send_replace(true);
        self.finished.notify_all();
        self.observe(super::lifecycle::LifecycleMachine::crash_before_reap);
        self.observe(|machine| machine.reaped(clean));
    }

    fn wait_process(&self, process: &mut Process, closed: &AtomicBool) {
        let mut reported = false;
        loop {
            match process.poll_exit(self.should_kill(closed)) {
                Ok(true) => return,
                Err(error) => log_reaper_error(&mut reported, error),
                _ => (),
            }
            std::thread::sleep(WAIT_INTERVAL);
        }
    }

    fn should_kill(&self, closed: &AtomicBool) -> bool {
        let mut state = self.state.lock().expect("worker state");
        if let Some(stopping) = state.stopping {
            return stopping.elapsed() >= STOP_TIMEOUT;
        }
        let expired = state.request_expired(Instant::now());
        if !closed.load(Ordering::Acquire) && !expired {
            return false;
        }
        self.stop_locked(&mut state);
        if expired {
            self.abandon_requests(&mut state);
        }
        drop(state);
        if expired {
            tracing::warn!(worker_kind = ?self.kind, error_kind = "request_timeout", "retiring stalled worker");
        }
        self.observe(super::lifecycle::LifecycleMachine::drain);
        false
    }

    pub(super) fn status(&self) -> Option<(bool, Reply)>
    where
        Reply: Clone,
    {
        let state = self.state.try_lock().ok()?;
        Some((state.stopping.is_none(), state.status.clone()?))
    }

    pub(super) fn running_id(&self) -> Option<u32> {
        self.state
            .lock()
            .ok()?
            .stopping
            .is_none()
            .then_some(self.pid)
    }

    pub(super) fn set_leases(&self, leases: usize) {
        let drained = {
            let mut state = self.state.lock().expect("worker state");
            state.leases = leases;
            self.stop_if_idle(&mut state)
        };
        if drained {
            self.observe(super::lifecycle::LifecycleMachine::drain);
        }
    }

    pub(super) fn wait_for_exit(&self) -> io::Result<()> {
        let reaped = self.reaped.lock().expect("worker reaper");
        let (reaped, _) = self
            .finished
            .wait_timeout_while(
                reaped,
                STOP_TIMEOUT + CLEANUP_TIMEOUT + DIAGNOSTICS_TIMEOUT,
                |reaped| reaped.is_none(),
            )
            .expect("wait for worker");
        if let Some(result) = &*reaped {
            result.clone().map_err(io::Error::other)
        } else {
            Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the worker did not finish exiting",
            ))
        }
    }

    pub(super) fn stop_if_idle(&self, state: &mut State<Reply>) -> bool {
        state.requests.is_empty() && state.leases == 0 && self.stop_locked(state)
    }

    pub(super) fn stop(&self) {
        let drained = self.stop_locked(&mut self.state.lock().expect("worker state"));
        if drained {
            self.observe(super::lifecycle::LifecycleMachine::drain);
        }
    }

    fn stop_locked(&self, state: &mut State<Reply>) -> bool {
        if state.stopping.is_some() {
            return false;
        }
        state.stopping = Some(Instant::now());
        axlauncher_expected_discard::discard_expected(
            self.writer.send(WriteFrame::Close),
            axlauncher_expected_discard::DiscardReason::ReceiverGone,
        );
        true
    }

    pub(super) fn failed(&self) {
        self.observe(super::lifecycle::LifecycleMachine::crash);
        let drained = {
            let mut state = self.state.lock().expect("worker state");
            let drained = self.stop_locked(&mut state);
            self.abandon_requests(&mut state);
            drained
        };
        if drained {
            self.observe(super::lifecycle::LifecycleMachine::drain);
        }
    }

    fn abandon_requests(&self, state: &mut State<Reply>) {
        for (_, mut pending) in state.requests.drain() {
            pending.deliver(Event::Disconnected);
        }
    }
}

fn log_reaper_error(reported: &mut bool, error: io::Error) {
    if !std::mem::replace(reported, true) {
        axlauncher_expected_discard::discard_expected(
            writeln!(
                io::stderr(),
                "Could not confirm embedded worker exit: {error}"
            ),
            axlauncher_expected_discard::DiscardReason::LogWriteBestEffort,
        );
    }
}

impl<Reply> State<Reply> {
    fn request_expired(&self, now: Instant) -> bool {
        self.requests
            .values()
            .any(|request| now.saturating_duration_since(request.started) >= REQUEST_TIMEOUT)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/workers/host/src/client/lifetime.rs"]
mod tests;
