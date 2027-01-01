// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use tokio::runtime::Handle;

use super::{BUS_SHUTDOWN_TIMEOUT, EventBus};

impl EventBus {
    // no-trace: event-bus lifecycle barrier with bounded drain; it has no operation trace context.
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
