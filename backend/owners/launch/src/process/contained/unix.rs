// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};

use rustix::io::Errno;
use rustix::process::{Pid, Signal, kill_process_group, test_kill_process_group};
use rustix::process::{WaitId, WaitIdOptions, waitid};

pub(super) struct Tree {
    leader: Option<Pid>,
}

pub(super) fn isolate(command: &mut Command) {
    command.process_group(0);
}

impl Tree {
    pub(super) fn new() -> io::Result<Self> {
        Ok(Self { leader: None })
    }

    pub(super) fn attach(&mut self, child: &Child) -> io::Result<()> {
        let leader = i32::try_from(child.id())
            .ok()
            .and_then(Pid::from_raw)
            .ok_or_else(|| io::Error::other("invalid contained process group"))?;
        self.leader = Some(leader);
        Ok(())
    }

    pub(super) fn terminate(&self) -> io::Result<()> {
        let Some(leader) = self.leader else {
            return Ok(());
        };
        match kill_process_group(leader, Signal::KILL) {
            Ok(()) | Err(Errno::SRCH) => Ok(()),
            Err(error) if zombie_group(error) => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    pub(super) fn leader_exited(&self) -> io::Result<bool> {
        let leader = self
            .leader
            .ok_or_else(|| io::Error::other("missing contained child"))?;
        Ok(waitid(
            WaitId::Pid(leader),
            WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT,
        )?
        .is_some())
    }

    pub(super) fn is_empty(&self) -> io::Result<bool> {
        let Some(leader) = self.leader else {
            return Ok(true);
        };
        match test_kill_process_group(leader) {
            Ok(()) => Ok(false),
            Err(Errno::SRCH) => Ok(true),
            Err(error) if zombie_group(error) => Ok(true),
            Err(error) => Err(error.into()),
        }
    }
}

fn zombie_group(error: Errno) -> bool {
    cfg!(target_os = "macos") && error == Errno::PERM
}
