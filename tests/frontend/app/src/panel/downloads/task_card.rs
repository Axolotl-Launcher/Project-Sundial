// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::downloads::{StageKind, StageState};
use axlauncher_core::desktop::events::DesktopLifecycle;
use axlauncher_core::desktop::installation::{InstallRequest, InstallTarget};
use axlauncher_core::desktop::settings::SettingsSnapshot;
use axlauncher_state::profile::Game;
use axlauncher_storage::DataDir;
use axlauncher_ui::{Element, ElementId, IntoElement};
use gpui::TestAppContext;

use super::{render_stage, stage_status_key};

#[test]
fn a_running_stage_shows_cancellation_while_the_task_settles() {
    assert_eq!(
        stage_status_key(StageState::Running, true),
        "downloads.cancelling"
    );
    assert_eq!(
        stage_status_key(StageState::Running, false),
        "downloads.running"
    );
    assert_eq!(
        stage_status_key(StageState::Pending, true),
        "downloads.stage.pending"
    );
    assert_eq!(
        stage_status_key(StageState::Done, true),
        "downloads.completed"
    );
}

#[test]
fn stage_rows_scope_the_repeated_accessibility_labels() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let center = events.download_center();
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let kinds = [
        StageKind::GameMetadata,
        StageKind::GameFiles,
        StageKind::JavaRuntime,
    ];
    let target = InstallTarget::for_game(&Game::new("1.21.11")).unwrap();
    let request = InstallRequest::new(
        &data,
        target,
        SettingsSnapshot::download_options(None),
        &events,
    )
    .unwrap();
    assert!(request.install(root.path()).is_err());
    let tasks = center.snapshot().1;
    let stages = tasks.first().unwrap().stages();

    let app = TestAppContext::single();
    app.update(|cx| {
        axlauncher_ui::kit::init(cx);
        let ids: Vec<_> = stages
            .iter()
            .filter(|stage| kinds.contains(&stage.kind()))
            .map(|&stage| render_stage(stage, false, false, cx).into_element().id())
            .collect();
        let expected =
            kinds.map(|kind| Some(ElementId::named_usize("download-stage", kind as usize)));
        assert_eq!(ids, expected);
    });
    app.quit();
}
