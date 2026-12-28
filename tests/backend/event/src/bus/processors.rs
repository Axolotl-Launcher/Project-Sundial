// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Mutex;

use crate::{EventDecision, EventProcessors, Postprocessor, Preprocessor};

use super::*;

struct Processed {
    allowed: bool,
    stages: Arc<Mutex<Vec<&'static str>>>,
}

impl EventPayload for Processed {
    const CATEGORY: EventCategory = EventCategory::System;
    const PHASE: LifecyclePhase = LifecyclePhase::Observed;
    const SCHEMA_VERSION: NonZeroU16 = NonZeroU16::MIN;
    const PROCESSORS: EventProcessors<Self> = EventProcessors::new(
        Preprocessor::Apply(|event| {
            event.payload().stages.lock().unwrap().push("preprocessor");
            Ok(if event.payload().allowed {
                PreOutcome::Continue
            } else {
                PreOutcome::Veto
            })
        }),
        Postprocessor::Apply {
            callback: |event, outcome| {
                assert_eq!(
                    outcome.decision == EventDecision::Allowed,
                    event.payload().allowed
                );
                event.payload().stages.lock().unwrap().push("postprocessor");
                Ok(())
            },
            handle_hooks: true,
        },
    );
}

struct ScopedCallbacks;

impl EventHandler<Processed> for ScopedCallbacks {
    async fn handle(
        &self,
        event: &EventEnvelope<Processed>,
        _: DeliveryAttempt,
    ) -> Result<HandlerOutcome, CallbackError> {
        event.payload().stages.lock().unwrap().push("handler");
        Ok(HandlerOutcome::Continue)
    }
}

impl PostHook<Processed> for ScopedCallbacks {
    async fn after(
        &self,
        event: &EventEnvelope<Processed>,
        _: DispatchOutcome,
    ) -> Result<(), CallbackError> {
        event.payload().stages.lock().unwrap().push("post-hook");
        Ok(())
    }
}

#[tokio::test]
async fn payload_processors_wrap_scoped_callbacks_even_when_processing_vetoes_the_event() {
    let bus = EventBus::new(BusConfig::default()).unwrap();
    let (options, scope) = (options("scoped", i16::MAX), EventScope::System);
    let _handler = bus
        .register(scope, Registration::handler(options, ScopedCallbacks))
        .unwrap();
    let _post_hook = bus
        .register(scope, Registration::post_hook(options, ScopedCallbacks))
        .unwrap();

    let stages = Arc::new(Mutex::new(Vec::new()));
    for (allowed, expected) in [
        (
            true,
            ["preprocessor", "handler", "postprocessor", "post-hook"].as_slice(),
        ),
        (
            false,
            ["preprocessor", "postprocessor", "post-hook"].as_slice(),
        ),
    ] {
        let payload = Processed {
            allowed,
            stages: Arc::clone(&stages),
        };
        let event = EventEnvelope::new(scope, EventOrigin::System, payload);
        let report = finish(bus.try_publish(event).unwrap()).await;
        assert_eq!(report.failed_post_hooks, 0);
        assert_eq!(std::mem::take(&mut *stages.lock().unwrap()), expected);
    }
}
