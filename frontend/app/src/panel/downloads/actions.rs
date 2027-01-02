// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::downloads::{DownloadTaskKind, NeedsAction, TaskId};

#[derive(Clone, Copy)]
pub(in crate::panel) enum ManualAction {
    Skip(TaskId),
    Abandon(TaskId),
    ChooseOptions(TaskId),
    Review(TaskId),
    OpenManual(TaskId),
    Retry(TaskId),
}

pub(super) fn task_actions(
    action: NeedsAction,
    id: TaskId,
    kind: DownloadTaskKind,
) -> Vec<(&'static str, &'static str, ManualAction)> {
    let mut actions = Vec::new();
    match action {
        NeedsAction::ChooseOptions { .. } => actions.push((
            "choose-options",
            "downloads.choose-options",
            ManualAction::ChooseOptions(id),
        )),
        NeedsAction::Review => {
            actions.push(("review", "downloads.review", ManualAction::Review(id)))
        }
        NeedsAction::ManualFiles { retry, .. } => {
            actions.push((
                "resolve",
                "modpack-attempt.resolve",
                ManualAction::OpenManual(id),
            ));
            if retry {
                actions.push(("retry", "modpacks.retry", ManualAction::Retry(id)));
            }
            if kind != DownloadTaskKind::ModpackUpgrade {
                actions.push(("skip", "downloads.skip", ManualAction::Skip(id)));
            }
        }
        NeedsAction::Retry => actions.push(("retry", "modpacks.retry", ManualAction::Retry(id))),
    }
    actions.push(("abandon", "downloads.abandon", ManualAction::Abandon(id)));
    actions
}
