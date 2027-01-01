// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::events::DesktopLifecycle;
use axlauncher_core::desktop::installation::{InstallRequest, InstallTarget};
use axlauncher_core::desktop::settings::SettingsSnapshot;
use axlauncher_state::profile::Game;
use axlauncher_storage::DataDir;

use super::*;

#[test]
fn byte_labels_omit_an_unknown_total() {
    let mib = 1024 * 1024;
    assert_eq!(byte_label(3 * mib, 0), "3.00 MiB");
    assert_eq!(byte_label(mib / 2, 2 * mib), "0.50 / 2.00 MiB");
    assert_eq!(speed_label(1.5 * MIB), "1.50 MiB/s");
}

#[test]
fn a_finished_task_is_never_featured_and_reports_no_progress() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let target = InstallTarget::for_game(&Game::new("1.21.11")).unwrap();
    let request = InstallRequest::new(
        &data,
        target,
        SettingsSnapshot::download_options(None),
        &events,
    )
    .unwrap();
    assert!(request.install(root.path()).is_err());
    let tasks = events.download_center().snapshot().1;
    let task = tasks.first().unwrap();
    assert!(task.state().is_finished());

    assert_eq!(featured(&tasks, Some(task.id())), None);
    assert_eq!(task_percent(task), None);
    assert_eq!(phase_key(task), "downloads.phase.processing");
}
