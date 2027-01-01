// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
pub enum WorkerLibrary {
    SeedMap,
}

impl WorkerLibrary {
    pub fn name(self) -> &'static str {
        match self {
            Self::SeedMap => "seed-map",
        }
    }

    pub fn log_module(self) -> &'static str {
        match self {
            Self::SeedMap => "worker",
        }
    }

    pub fn path(self, scratch: &Path) -> PathBuf {
        scratch.join(
            std::env::consts::DLL_PREFIX.to_owned() + self.name() + std::env::consts::DLL_SUFFIX,
        )
    }
}
