// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::{Path, PathBuf};

use axlauncher_event::{EventId, EventScope};
use axlauncher_storage::InstanceArt;

use super::{InstallRequest, InstallTarget, InstanceId, TaskStages};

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

impl InstallTarget {
    // no-trace: lightweight value or path helper owned by the traced caller
    pub fn for_creation(game: &crate::desktop::data::GameSelection) -> Option<Self> {
        Self::build(&game.0, true)
    }
}

impl InstallRequest {
    pub(super) fn with_task(mut self, task: TaskStages) -> Self {
        self.task = Some(task);
        self
    }

    // no-trace: pure accessor of the install event scope
    pub fn scope(&self) -> EventScope {
        self.scope
    }

    // no-trace: pure accessor of the reserved terminal identity
    pub fn terminal_id(&self) -> EventId {
        self.terminal
            .as_ref()
            .expect("install terminal reservation")
            .id()
    }

    // no-trace: plain field assignment on a request value
    pub fn with_instance(mut self, instance: Option<InstanceId>) -> Self {
        self.instance = instance;
        self
    }

    pub(in crate::desktop) fn with_mods_directory(mut self, mods: PathBuf) -> Self {
        self.mods = Some(mods);
        self
    }

    // no-trace: lightweight value or path helper owned by the traced caller
    pub fn with_creation_artwork(mut self, artwork: CreationArtwork) -> Self {
        self.artwork = artwork;
        self
    }

    // no-trace: lightweight value or path helper owned by the traced caller
    pub fn with_companions(mut self, companions: Vec<CompanionMod>) -> Self {
        self.companions = companions;
        self
    }

    // no-trace: lightweight value or path helper owned by the traced caller
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
}
