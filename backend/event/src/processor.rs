// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;
use std::time::Duration;

use crate::{
    CallbackError, CallbackOptions, DispatchOutcome, EventEnvelope, EventPayload, PostHook,
    Postprocessor, PreHook, PreOutcome, Preprocessor, Registration,
    contract::{After, Before},
    diagnostics::CallbackObserver,
};

const TIMEOUT: Duration = Duration::from_secs(1);

pub(crate) type ProcessorRegistrations = (Option<Registration>, Option<Registration>);

pub(crate) fn registrations<E: EventPayload>() -> ProcessorRegistrations {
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

pub(crate) fn instrument(
    (before, after): ProcessorRegistrations,
    observer: Option<&Arc<dyn CallbackObserver>>,
) -> ProcessorRegistrations {
    let Some(observer) = observer else {
        return (before, after);
    };
    (
        before.map(|registration| registration.with_observer(Arc::clone(observer))),
        after.map(|registration| registration.with_observer(Arc::clone(observer))),
    )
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
