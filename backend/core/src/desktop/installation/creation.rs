// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::{Path, PathBuf};

use axlauncher_storage::InstanceArt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompanionMod {
    FabricApi,
}

#[derive(Clone, Debug, Default)]
pub struct CreationArtwork {
    pub icon: Option<PathBuf>,
    pub cover: Option<PathBuf>,
}

impl CreationArtwork {
    pub(in crate::desktop) fn is_empty(&self) -> bool {
        self.icon.is_none() && self.cover.is_none()
    }

    pub(in crate::desktop) fn entries(&self) -> impl Iterator<Item = (InstanceArt, &Path)> {
        [
            (InstanceArt::Icon, self.icon.as_deref()),
            (InstanceArt::Cover, self.cover.as_deref()),
        ]
        .into_iter()
        .filter_map(|(kind, source)| source.map(|source| (kind, source)))
    }
}
