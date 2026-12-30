// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use tokio::runtime::Handle;

use super::{BUS_SHUTDOWN_TIMEOUT, EventBus};

impl EventBus {
    // no-trace: event-bus lifecycle barrier with bounded drain; it has no operation trace context.
    /// Closes admission and waits up to `BUS_SHUTDOWN_TIMEOUT` for active scopes
    /// to drain. Returns whether all scopes drained before the deadline; without
    /// a Tokio runtime it cannot wait and returns the current drained state.
    pub async fn shutdown(&self) -> bool {
        self.close();
        let mut notified = self.shared.drained.notified();
        let has_runtime = Handle::try_current().is_ok();
        let deadline = tokio::time::Instant::now() + BUS_SHUTDOWN_TIMEOUT;
        let drained = || self.shared.queue().drained();
        while has_runtime && !drained() && tokio::time::timeout_at(deadline, notified).await.is_ok()
        {
            notified = self.shared.drained.notified();
        }
        let complete = drained();
        if !complete && has_runtime {
            tracing::warn!(timeout = ?BUS_SHUTDOWN_TIMEOUT, "event bus shutdown timed out");
        } else if !complete {
            tracing::warn!("event bus shutdown could not wait for active scopes without a runtime");
        }
        self.shared.trace.finish_diagnostics();
        complete
    }
}
