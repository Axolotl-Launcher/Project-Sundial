// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Event, Output, State};
use axlauncher_observability::TraceContext;
use std::time::Instant;
use tokio::sync::mpsc::UnboundedSender;

pub(super) struct Pending<Reply> {
    pub(super) started: Instant,
    pub(super) trace: Option<TraceContext>,
    pub(super) sender: UnboundedSender<Event<Reply>>,
}

impl<Reply> Pending<Reply> {
    pub(super) fn new(sender: UnboundedSender<Event<Reply>>, trace: Option<TraceContext>) -> Self {
        Self {
            sender,
            trace,
            started: Instant::now(),
        }
    }

    pub(super) fn deliver(&mut self, event: Event<Reply>) {
        let _ = self.sender.send(event);
    }
}

impl<Reply> State<Reply> {
    pub(super) fn deliver(&mut self, output: Output<Reply>) -> Option<()> {
        // Reject a broken pipe's correlation before consuming the reservation.
        if let Output::Event { id, trace, .. } | Output::Finished { id, trace, .. } = &output
            && self.requests.get(id)?.trace != *trace
        {
            return None;
        }
        match output {
            Output::Ready | Output::StartupFailed(_) => return None,
            Output::Status(status) => self.status = Some(status),
            Output::Event { id, reply, .. } => {
                self.requests.get_mut(&id)?.deliver(Event::Reply(reply));
            }
            Output::Finished { id, result, .. } => {
                self.requests.remove(&id)?.deliver(Event::Finished(result));
            }
        }
        Some(())
    }
}
