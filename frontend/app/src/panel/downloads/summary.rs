// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::downloads::{
    DownloadTaskKind, StageKind, StageSnapshot, StageState, TaskId, TaskSnapshot, TaskState,
};

use super::MIB;
use axlauncher_core::desktop::installation::InstallPurpose;

pub(super) fn task_title(task: &TaskSnapshot, cx: &axlauncher_ui::App) -> String {
    task.artwork()
        .item_label(crate::i18n::tr(cx, "discover.list-separator"))
        .unwrap_or_else(|| task.label().to_owned())
}

pub(super) fn active_stage(task: &TaskSnapshot) -> Option<StageSnapshot> {
    task.stages()
        .iter()
        .copied()
        .find(|stage| stage.state() == StageState::Running)
}

pub(super) fn has_sweep(task: &TaskSnapshot) -> bool {
    task.state() == TaskState::Running && !task.cancelling() && active_stage(task).is_some()
}

pub(super) fn stage_percent(stage: StageSnapshot) -> Option<f32> {
    if stage.bytes_expected() > 0 {
        return Some(100. * stage.bytes_received() as f32 / stage.bytes_expected() as f32);
    }
    if stage.files_expected() == 0 {
        return None;
    }
    let processed = stage.files_done().saturating_add(stage.files_failed());
    Some(100. * processed as f32 / stage.files_expected() as f32)
}

pub(super) fn task_percent(task: &TaskSnapshot) -> Option<f32> {
    if task.state() != TaskState::Running {
        return None;
    }
    active_stage(task).and_then(stage_percent)
}

pub(super) fn featured(tasks: &[TaskSnapshot], previous: Option<TaskId>) -> Option<TaskId> {
    let measurable = |task: &&TaskSnapshot| task_percent(task).is_some();
    let unfinished = || tasks.iter().filter(|task| !task.state().is_finished());
    unfinished()
        .filter(measurable)
        .find(|task| Some(task.id()) == previous)
        .or_else(|| unfinished().find(measurable))
        .or_else(|| unfinished().find(|task| Some(task.id()) == previous))
        .or_else(|| unfinished().next())
        .map(TaskSnapshot::id)
}

pub(super) fn phase_key(task: &TaskSnapshot) -> &'static str {
    let Some(stage) = active_stage(task) else {
        return "downloads.phase.processing";
    };
    match stage.kind() {
        StageKind::ResolvePack => "downloads.phase.resolve-pack",
        StageKind::PackArchive => "downloads.phase.pack-archive",
        StageKind::PackFiles
        | StageKind::ManualFiles
        | StageKind::Overrides
        | StageKind::ContentFiles => "downloads.phase.content",
        StageKind::GameMetadata | StageKind::LoaderInstaller | StageKind::GameFiles => {
            "downloads.phase.game"
        }
        StageKind::JavaRuntime => "downloads.phase.java",
        StageKind::LoaderProcessors => "downloads.phase.verify",
        StageKind::Publish => "downloads.phase.finish",
    }
}

pub(super) fn byte_label(received: u64, expected: u64) -> String {
    if expected == 0 {
        return format!("{:.2} MiB", received as f64 / MIB);
    }
    format!(
        "{:.2} / {:.2} MiB",
        received as f64 / MIB,
        expected as f64 / MIB
    )
}

pub(super) fn speed_label(speed: f64) -> String {
    format!("{:.2} MiB/s", speed / MIB)
}

pub(super) fn stage_key(stage: StageKind) -> &'static str {
    match stage {
        StageKind::ResolvePack => "downloads.stage.resolve-pack",
        StageKind::PackArchive => "downloads.stage.pack-archive",
        StageKind::PackFiles => "downloads.stage.pack-files",
        StageKind::ManualFiles => "downloads.stage.manual-files",
        StageKind::Overrides => "downloads.stage.overrides",
        StageKind::GameMetadata => "downloads.stage.game-metadata",
        StageKind::LoaderInstaller => "downloads.stage.loader-installer",
        StageKind::GameFiles => "downloads.stage.game-files",
        StageKind::JavaRuntime => "downloads.stage.java",
        StageKind::LoaderProcessors => "downloads.stage.processors",
        StageKind::ContentFiles => "downloads.stage.content",
        StageKind::Publish => "downloads.stage.publish",
    }
}

pub(super) fn description(
    kind: DownloadTaskKind,
    target: Option<&str>,
    cx: &axlauncher_ui::App,
) -> String {
    let label = crate::i18n::tr(cx, kind_key(kind));
    match (target, kind) {
        (
            Some(name),
            DownloadTaskKind::ContentInstall
            | DownloadTaskKind::ContentSwitch
            | DownloadTaskKind::ContentUpgrade,
        ) => format!("{label} · {name}"),
        _ => label.to_owned(),
    }
}

fn kind_key(kind: DownloadTaskKind) -> &'static str {
    match kind {
        DownloadTaskKind::Install { purpose } => match purpose {
            InstallPurpose::Profile | InstallPurpose::GamePreparation => "downloads.kind.install",
            InstallPurpose::Repair => "downloads.kind.repair",
            InstallPurpose::NewInstance => "downloads.kind.new-instance",
            InstallPurpose::JavaRuntime => "downloads.stage.java",
        },
        DownloadTaskKind::Modpack => "downloads.kind.modpack",
        DownloadTaskKind::ModpackUpgrade => "downloads.kind.modpack-upgrade",
        DownloadTaskKind::ContentSwitch => "downloads.kind.switch",
        DownloadTaskKind::ContentInstall => "downloads.kind.content-install",
        DownloadTaskKind::ContentUpgrade => "downloads.kind.upgrade",
        DownloadTaskKind::CatalogFile => "downloads.kind.catalog",
        DownloadTaskKind::RoomHelper => "downloads.kind.room-helper",
        DownloadTaskKind::Diagnostic => "downloads.kind.diagnostic",
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/downloads/summary.rs"]
mod tests;
