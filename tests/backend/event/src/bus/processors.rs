// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Mutex;

use crate::{
    BusConfig, CallbackCompletion, CallbackObservation, CallbackObserver, CallbackStage, EventBus,
    EventDecision, EventMetadata, EventProcessors, FailureKind, Postprocessor, Preprocessor,
    Registration,
};

use super::*;

struct Processed {
    allowed: bool,
    preprocess_error: bool,
    stages: Arc<Mutex<Vec<&'static str>>>,
}

impl EventPayload for Processed {
    const CATEGORY: EventCategory = EventCategory::System;
    const PHASE: LifecyclePhase = LifecyclePhase::Observed;
    const SCHEMA_VERSION: NonZeroU16 = NonZeroU16::MIN;
    const PROCESSORS: EventProcessors<Self> = EventProcessors::new(
        Preprocessor::Apply(|event| {
            let payload = event.payload();
            payload.stages.lock().unwrap().push("preprocessor");
            if payload.preprocess_error {
                return Err(CallbackError::Permanent);
            }
            Ok(if payload.allowed {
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
            preprocess_error: false,
            stages: Arc::clone(&stages),
        };
        let event = EventEnvelope::new(scope, EventOrigin::System, payload);
        let report = finish(bus.try_publish(event).unwrap()).await;
        assert_eq!(report.failed_post_hooks, 0);
        assert_eq!(std::mem::take(&mut *stages.lock().unwrap()), expected);
    }
}

#[derive(Default)]
struct ProcessorTelemetry {
    started: Mutex<Vec<(&'static str, CallbackStage)>>,
    finished: Mutex<Vec<(&'static str, CallbackStage, CallbackCompletion)>>,
}

impl CallbackObserver for ProcessorTelemetry {
    fn started(&self, _: EventMetadata, stage: CallbackStage, callback: &'static str) {
        self.started.lock().unwrap().push((callback, stage));
    }

    fn finished(
        &self,
        _: EventMetadata,
        stage: CallbackStage,
        callback: &'static str,
        observation: CallbackObservation,
    ) {
        self.finished
            .lock()
            .unwrap()
            .push((callback, stage, observation.completion));
    }
}

#[tokio::test]
async fn payload_preprocessor_errors_do_not_skip_scoped_callbacks_and_emit_telemetry() {
    let recorder = Arc::new(ProcessorTelemetry::default());
    let observer: Arc<dyn CallbackObserver> = recorder.clone();
    let (bus, _diagnostics) =
        EventBus::with_diagnostics_and_observer(BusConfig::default(), None, Some(observer.clone()))
            .unwrap();
    let scope = EventScope::System;
    let registration = options("scoped", i16::MAX);
    let _registered = [
        bus.register(
            scope,
            Registration::handler(registration, ScopedCallbacks).with_observer(observer.clone()),
        )
        .unwrap(),
        bus.register(
            scope,
            Registration::post_hook(registration, ScopedCallbacks).with_observer(observer),
        )
        .unwrap(),
    ];
    let stages = Arc::new(Mutex::new(Vec::new()));
    let event = EventEnvelope::new(
        scope,
        EventOrigin::System,
        Processed {
            allowed: true,
            preprocess_error: true,
            stages: Arc::clone(&stages),
        },
    );
    let report = finish(bus.try_publish(event).unwrap()).await;
    assert_eq!(report.outcome.decision, EventDecision::Allowed);
    assert_eq!(report.outcome.failed_pre_hooks, 1);
    assert_eq!(report.outcome.successful_handlers, 1);
    assert_eq!(report.failed_post_hooks, 0);
    assert_eq!(
        std::mem::take(&mut *stages.lock().unwrap()),
        ["preprocessor", "handler", "postprocessor", "post-hook"].as_slice()
    );
    let started = recorder.started.lock().unwrap();
    assert_eq!(started.len(), 4);
    assert_eq!(started[0], ("payload-preprocessor", CallbackStage::Pre));
    assert_eq!(started[2], ("payload-postprocessor", CallbackStage::Post));
    let finished = recorder.finished.lock().unwrap();
    assert_eq!(finished.len(), 4);
    assert_eq!(finished[0].0, "payload-preprocessor");
    assert_eq!(finished[0].1, CallbackStage::Pre);
    assert_eq!(
        finished[0].2,
        CallbackCompletion::Failed(FailureKind::Permanent)
    );
    assert!(
        finished[1..]
            .iter()
            .all(|(_, _, completion)| *completion == CallbackCompletion::Completed)
    );
}
