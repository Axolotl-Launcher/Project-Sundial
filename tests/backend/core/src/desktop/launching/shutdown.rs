// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn shutdown_cancels_a_launch_before_it_starts() {
    use std::sync::mpsc;
    use std::time::Duration;

    use axlauncher_event::{
        CallbackError, CallbackOptions, DispatchOutcome, EventEnvelope, PostHook, Registration,
    };

    struct Terminal(mpsc::Sender<LaunchTerminal>);

    impl PostHook<LaunchTerminal> for Terminal {
        async fn after(
            &self,
            event: &EventEnvelope<LaunchTerminal>,
            _: DispatchOutcome,
        ) -> Result<(), CallbackError> {
            self.0.send(event.payload().clone()).unwrap();
            Ok(())
        }
    }

    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let job = java_profile_job(&data);
    let mut lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let attempt = LaunchAttempt::begin(job, &events).unwrap();
    let (sent, received) = mpsc::channel();
    let _terminal = events
        .register(
            EventScope::System,
            Registration::post_hook(
                CallbackOptions::new("launch-shutdown-test", 0, Duration::from_secs(5)),
                Terminal(sent),
            ),
        )
        .unwrap();
    let shutdown = lifecycle.begin_shutdown().unwrap();
    let failure = attempt
        .run(
            Player::Offline(Session::offline("Player")),
            SettingsSnapshot::download_options(None),
        )
        .unwrap_err();
    assert!(matches!(failure, LaunchFailure::Canceled));
    let terminal = received.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(terminal.outcome(), LaunchOutcome::Canceled);
    assert!(received.try_recv().is_err());
    shutdown.join().unwrap();
}
