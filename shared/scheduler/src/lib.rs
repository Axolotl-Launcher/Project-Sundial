// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod error;
mod frontend;
mod reply;

#[cfg(test)]
#[path = "../../../tests/shared/scheduler/src/reply.rs"]
mod reply_tests;

#[cfg(test)]
#[path = "../../../tests/shared/scheduler/src/frontend.rs"]
mod frontend_tests;

pub use axlauncher_event::{
    CallbackOptions, EventEnvelope, EventId, EventMetadata, EventOrigin, EventPayload, EventScope,
    HandlerOutcome,
};
pub use error::SchedulerError;
pub use frontend::{FrontendScheduler, UiKey};
pub use reply::Reply;
