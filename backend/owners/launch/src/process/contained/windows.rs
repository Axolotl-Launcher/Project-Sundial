// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::io;
use std::process::{Child, Command};

use axlauncher_host_shell::windows::JobObject;

pub(super) struct Tree {
    job: JobObject,
}

pub(super) fn isolate(command: &mut Command) {
    axlauncher_host_shell::windows::isolate_suspended(command);
}

impl Tree {
    pub(super) fn new() -> io::Result<Self> {
        Ok(Self {
            job: JobObject::kill_on_close()?,
        })
    }

    pub(super) fn attach(&mut self, child: &Child) -> io::Result<()> {
        self.job.assign(child)?;
        axlauncher_host_shell::windows::resume_primary_thread(child.id())
    }

    pub(super) fn terminate(&self) -> io::Result<()> {
        self.job.terminate()
    }

    pub(super) fn is_empty(&self) -> io::Result<bool> {
        Ok(self.job.active_processes()? == 0)
    }
}
