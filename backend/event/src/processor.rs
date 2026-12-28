// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::time::Duration;

use crate::{
    CallbackError, CallbackOptions, DispatchOutcome, EventEnvelope, EventPayload, PostHook,
    PreHook, PreOutcome, Registration,
};

type Before<E> = fn(&EventEnvelope<E>) -> Result<PreOutcome, CallbackError>;
type After<E> = fn(&EventEnvelope<E>, DispatchOutcome) -> Result<(), CallbackError>;

/// The type-owned decision that runs before scoped pre-hooks and handlers.
pub enum Preprocessor<E> {
    PassThrough,
    Apply(Before<E>),
}

/// The type-owned post-dispatch route and optional initial callback.
pub enum Postprocessor<E> {
    NoHandleChange,
    HandleHooks,
    Apply {
        callback: After<E>,
        handle_hooks: bool,
    },
}

/// Each payload declares both dispatch phases. Callbacks are synchronous and
/// must complete promptly without blocking or performing I/O.
pub struct EventProcessors<E> {
    pre: Preprocessor<E>,
    post: Postprocessor<E>,
}

impl<E> EventProcessors<E> {
    pub const OBSERVE_ONLY: Self =
        Self::new(Preprocessor::PassThrough, Postprocessor::NoHandleChange);
    pub const WITH_HANDLE_HOOKS: Self =
        Self::new(Preprocessor::PassThrough, Postprocessor::HandleHooks);

    pub const fn new(pre: Preprocessor<E>, post: Postprocessor<E>) -> Self {
        Self { pre, post }
    }

    pub const fn allows_handle_hooks(&self) -> bool {
        match self.post {
            Postprocessor::NoHandleChange => false,
            Postprocessor::HandleHooks => true,
            Postprocessor::Apply { handle_hooks, .. } => handle_hooks,
        }
    }
}

const TIMEOUT: Duration = Duration::from_secs(1);

pub(crate) type ProcessorRegistrations = (Option<Registration>, Option<Registration>);

impl<E: EventPayload> EventProcessors<E> {
    pub(crate) fn registrations() -> ProcessorRegistrations {
        let processors = E::PROCESSORS;
        let before = match processors.pre {
            Preprocessor::PassThrough => None,
            Preprocessor::Apply(run) => Some(Registration::pre_hook(
                CallbackOptions::new("payload-preprocessor", 0, TIMEOUT),
                BeforeHook(run),
            )),
        };
        let after = match processors.post {
            Postprocessor::Apply { callback, .. } => Some(Registration::post_hook(
                CallbackOptions::new("payload-postprocessor", 0, TIMEOUT),
                AfterHook(callback),
            )),
            Postprocessor::NoHandleChange | Postprocessor::HandleHooks => None,
        };
        (before, after)
    }
}

struct BeforeHook<E>(Before<E>);

impl<E: EventPayload> PreHook<E> for BeforeHook<E> {
    async fn before(&self, event: &EventEnvelope<E>) -> Result<PreOutcome, CallbackError> {
        (self.0)(event)
    }
}

struct AfterHook<E>(After<E>);

impl<E: EventPayload> PostHook<E> for AfterHook<E> {
    async fn after(
        &self,
        event: &EventEnvelope<E>,
        outcome: DispatchOutcome,
    ) -> Result<(), CallbackError> {
        (self.0)(event, outcome)
    }
}
