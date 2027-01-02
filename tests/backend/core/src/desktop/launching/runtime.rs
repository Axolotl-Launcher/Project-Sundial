// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn an_installed_game_with_missing_java_admits_runtime_preparation() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let job = java_profile_job(&data);
    let manifest = data
        .game()
        .version_path(job.version_id(), VersionPath::Document);
    std::fs::write(manifest, r#"{"id":"1.21.11","javaVersion":{"majorVersion":42},"downloads":{"client":{"url":"https://example.invalid/client.jar","size":6}}}"#).unwrap();
    job.check_files().unwrap();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let attempt = LaunchAttempt::begin(job, &events).unwrap();
    let (_terminal, received) = super::installation::watch_attempt(&events, &attempt);
    let result = attempt.run(
        Player::offline("Player"),
        SettingsSnapshot::download_options(None),
    );
    assert!(
        matches!(result, Err(LaunchFailure::Failed(reason)) if reason.contains("installation is not enabled"))
    );
    let terminal = received
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    assert_eq!(
        terminal.outcome(),
        LaunchOutcome::Failed(LaunchFailureKind::JavaRequired(42))
    );
    assert!(
        terminal
            .reason()
            .unwrap()
            .contains("installation is not enabled")
    );
    assert!(!terminal.has_report());
    assert!(received.try_recv().is_err());
    let (_, tasks) = events.download_center().snapshot();
    assert!(tasks.iter().any(|task| task.kind()
        == crate::desktop::downloads::DownloadTaskKind::Install {
            purpose: crate::desktop::downloads::InstallPurpose::JavaRuntime,
        }));
}
