// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::{
    data::GameSelection,
    launching::{self, LoaderBuild, LoaderKind, MinecraftVersionKind},
    settings::LauncherLanguage,
};
use axlauncher_ui::{SearchableVec, SelectItem, SharedString};

use super::AUTOMATIC;
use crate::i18n::text;

pub(super) fn category_key(kind: MinecraftVersionKind) -> &'static str {
    match kind {
        MinecraftVersionKind::Release => "instances.create.minecraft.type.release",
        MinecraftVersionKind::Snapshot => "instances.create.minecraft.type.snapshot",
        MinecraftVersionKind::PreRelease => "instances.create.minecraft.type.pre-release",
        MinecraftVersionKind::ReleaseCandidate => {
            "instances.create.minecraft.type.release-candidate"
        }
        MinecraftVersionKind::AprilFools => "instances.create.minecraft.type.fools",
        MinecraftVersionKind::Ancient => "instances.create.minecraft.type.ancient",
        MinecraftVersionKind::Other => "instances.create.minecraft.type.other",
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum VersionCategory {
    #[default]
    All,
    Release,
    Snapshot,
    Candidates,
    Fools,
    Ancient,
}

impl VersionCategory {
    const ALL: [Self; 6] = [
        Self::All,
        Self::Release,
        Self::Snapshot,
        Self::Candidates,
        Self::Fools,
        Self::Ancient,
    ];

    pub(super) fn id(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Release => "release",
            Self::Snapshot => "snapshot",
            Self::Candidates => "candidates",
            Self::Fools => "fools",
            Self::Ancient => "ancient",
        }
    }

    pub(super) fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|category| category.id() == id)
    }

    fn label_key(self) -> &'static str {
        match self {
            Self::All => "library.all",
            Self::Release => "instances.create.minecraft.type.release",
            Self::Snapshot => "instances.create.minecraft.type.snapshot",
            Self::Candidates => "instances.create.minecraft.type.candidates",
            Self::Fools => "instances.create.minecraft.type.fools",
            Self::Ancient => "instances.create.minecraft.type.ancient",
        }
    }

    pub(super) fn accepts(self, kind: MinecraftVersionKind) -> bool {
        match self {
            Self::All => true,
            Self::Release => kind == MinecraftVersionKind::Release,
            Self::Snapshot => kind == MinecraftVersionKind::Snapshot,
            Self::Candidates => matches!(
                kind,
                MinecraftVersionKind::PreRelease | MinecraftVersionKind::ReleaseCandidate
            ),
            Self::Fools => kind == MinecraftVersionKind::AprilFools,
            Self::Ancient => kind == MinecraftVersionKind::Ancient,
        }
    }
}

pub(super) fn category_choices(language: LauncherLanguage) -> SearchableVec<Choice> {
    SearchableVec::new(
        VersionCategory::ALL
            .into_iter()
            .map(|category| Choice::new(category.id(), text(language, category.label_key())))
            .collect::<Vec<_>>(),
    )
}

#[derive(Clone)]
pub(super) struct Choice {
    id: SharedString,
    label: SharedString,
}

impl Choice {
    pub(super) fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
        }
    }
}

impl SelectItem for Choice {
    type Value = SharedString;

    fn title(&self) -> SharedString {
        self.label.clone()
    }

    fn value(&self) -> &Self::Value {
        &self.id
    }
}

pub(super) fn loader_choices(language: LauncherLanguage) -> SearchableVec<Choice> {
    SearchableVec::new(loader_options(language).collect::<Vec<_>>())
}

pub(super) fn loader_options(language: LauncherLanguage) -> impl Iterator<Item = Choice> {
    std::iter::once(Choice::new(
        GameSelection::VANILLA_KIND,
        text(language, "instances.create.loader.vanilla"),
    ))
    .chain(launching::supported_loaders().map(|kind| Choice::new(kind.as_str(), kind_label(kind))))
}

pub(super) fn kind_label(kind: LoaderKind) -> &'static str {
    match kind {
        LoaderKind::Fabric => "Fabric",
        LoaderKind::LegacyFabric => "Legacy Fabric",
        LoaderKind::Quilt => "Quilt",
        LoaderKind::Forge => "Forge",
        LoaderKind::NeoForge => "NeoForge",
        LoaderKind::OptiFine => "OptiFine",
    }
}

pub(super) fn loader_build_choices(
    kind: Option<LoaderKind>,
    versions: &[LoaderBuild],
    language: LauncherLanguage,
) -> SearchableVec<Choice> {
    let stability_label = if kind == Some(LoaderKind::Forge) {
        text(language, "instances.create.loader.recommended")
    } else {
        text(language, "instances.create.loader.stable")
    };
    let mut choices = SearchableVec::new(vec![Choice::new(
        AUTOMATIC,
        text(language, "instances.create.loader.automatic"),
    )]);
    for version in versions {
        let label = if version.is_stable() {
            format!("{} · {stability_label}", version.version())
        } else {
            version.version().to_owned()
        };
        choices.push(Choice::new(version.version().to_owned(), label));
    }
    choices
}
