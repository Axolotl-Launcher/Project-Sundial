// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_event::CallbackOptions;
use axlauncher_scheduler_backend::{BackendScheduler, Command, Finalizer, Handler, Pipeline};

pub(super) fn command_pipeline<C, F>(
    scheduler: &BackendScheduler,
    finalizer: F,
    options: CallbackOptions,
    handler: impl Handler<C>,
) -> Pipeline<C, F>
where
    C: Command,
    F: Finalizer<C>,
{
    Pipeline::builder(scheduler, finalizer)
        .handler(options, handler)
        .build()
}
