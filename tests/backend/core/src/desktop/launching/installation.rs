// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::desktop::events::{EventView, ScopedSubscription, UiDelivery};
use std::{sync::mpsc, time::Duration};

pub(super) fn watch_attempt(
    events: &DesktopEvents,
    attempt: &LaunchAttempt,
) -> (ScopedSubscription, mpsc::Receiver<LaunchTerminal>) {
    let (sent, received) = mpsc::channel();
    let subscription = events
        .register_terminal_hook(
            attempt.terminal_id(),
            "test-prepare-terminal",
            move |event: EventView<LaunchTerminal>| match sent.send(event.payload().clone()) {
                Ok(()) => UiDelivery::Delivered,
                Err(_) => UiDelivery::Closed,
            },
        )
        .unwrap();
    (subscription, received)
}

#[test]
fn a_profile_without_game_files_attempts_install_before_launching() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let game = Game::new("1.21.11").with_loader("fabric", None);
    let profiles = data.path(DataPath::Profiles);
    profile::create(profiles, "Fixture", game).unwrap();
    let discovered = profile::discover(profiles);
    let job = launch_profile(&data, &discovered.instances[0], "Player".into(), None)
        .expect("an unresolved loader can enter the launch flow");
    assert_eq!(job.game_root(), data.game().root());
    assert_eq!(job.version_id(), "1.21.11");
    assert!(job.instance_directory().starts_with(profiles));

    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let directory = job.instance_directory().to_path_buf();
    let attempt = LaunchAttempt::begin(job, &events).unwrap();
    let (_terminal, received) = watch_attempt(&events, &attempt);
    assert!(events.content_tasks().is_running(&directory));
    let failure = attempt
        .run(
            Player::Offline(Session::offline("Player")),
            SettingsSnapshot::download_options(None),
        )
        .unwrap_err();
    assert!(!events.content_tasks().is_running(&directory));
    assert!(
        matches!(failure, LaunchFailure::Failed(reason) if reason.contains("installation is not enabled"))
    );
    assert_eq!(events.download_center().snapshot().1.len(), 1);
    let terminal = received.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(
        terminal.outcome(),
        LaunchOutcome::Failed(LaunchFailureKind::NeedsInstall)
    );
    assert!(
        terminal
            .reason()
            .unwrap()
            .contains("installation is not enabled")
    );
    assert!(!terminal.has_report());
    assert!(received.try_recv().is_err());
}
