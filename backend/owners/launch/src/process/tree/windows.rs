// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::io;
use std::process::Child;

use axlauncher_host_shell::windows::JobObject;

pub(crate) struct Tree {
    job: JobObject,
    attached: bool,
}

impl Tree {
    pub(in crate::process) fn new() -> io::Result<Self> {
        Ok(Self {
            job: JobObject::detached()?,
            attached: false,
        })
    }

    pub(in crate::process) fn attach(&mut self, child: &Child) -> io::Result<()> {
        self.job.assign(child)?;
        self.attached = true;
        Ok(())
    }

    pub(in crate::process) fn poll_exit(
        &self,
        child: &mut Child,
        stopped: bool,
    ) -> io::Result<Option<std::process::ExitStatus>> {
        let status = child.try_wait()?;
        if status.is_some() && stopped && self.attached {
            self.terminate(child)?;
        }
        Ok(status)
    }

    pub(in crate::process) fn process_ids(&self, child: &Child) -> io::Result<Vec<u32>> {
        if !self.attached {
            return Ok(vec![child.id()]);
        }
        self.job.process_ids()
    }

    pub(in crate::process) fn terminate(&self, child: &mut Child) -> io::Result<()> {
        if !self.attached {
            return child.kill();
        }
        self.job.terminate()
    }

    pub(in crate::process) fn interrupt(&self) -> io::Result<()> {
        Ok(())
    }
}
