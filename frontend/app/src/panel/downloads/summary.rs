// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::downloads::{
    StageKind, StageSnapshot, StageState, TaskId, TaskSnapshot, TaskState,
};

use super::MIB;

pub(super) fn active_stage(task: &TaskSnapshot) -> Option<StageSnapshot> {
    task.stages()
        .iter()
        .copied()
        .find(|stage| stage.state() == StageState::Running)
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

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/downloads/summary.rs"]
mod tests;
