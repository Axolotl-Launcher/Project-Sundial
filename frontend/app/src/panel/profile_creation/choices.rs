// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Minecraft labels and loader choices for the instance form.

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
        MinecraftVersionKind::OldBeta => "instances.create.minecraft.type.old_beta",
        MinecraftVersionKind::OldAlpha => "instances.create.minecraft.type.old_alpha",
        MinecraftVersionKind::Other => "instances.create.minecraft.type.other",
    }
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
    .chain(launching::supported_loaders().map(|kind| {
        let label = match kind {
            LoaderKind::Fabric => "Fabric",
            LoaderKind::LegacyFabric => "Legacy Fabric",
            LoaderKind::Quilt => "Quilt",
            LoaderKind::Forge => "Forge",
            LoaderKind::NeoForge => "NeoForge",
            LoaderKind::OptiFine => "OptiFine",
        };
        Choice::new(kind.as_str(), label)
    }))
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
