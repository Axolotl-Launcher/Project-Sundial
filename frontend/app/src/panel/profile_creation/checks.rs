// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::events::DesktopEvents;
use axlauncher_core::desktop::launching::{self, LoaderKind};
use axlauncher_core::desktop::loader_support::{self, ADJUNCT_KINDS};
use axlauncher_core::desktop::settings::DownloadOptions;
use axlauncher_ui::{App, SharedString};

use crate::i18n::tr;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Compatibility {
    #[default]
    Pending,
    Compatible,
    Incompatible,
    Failed,
}

pub(super) async fn check_adjuncts(
    events: &DesktopEvents,
    downloads: &DownloadOptions,
    target: (SharedString, LoaderKind),
) -> (Vec<(LoaderKind, Compatibility)>, Compatibility) {
    let (game, primary) = target;
    let mut checks = Vec::new();
    for kind in applicable(primary) {
        let reply = launching::adjunct_versions(events, downloads.clone(), kind, game.to_string());
        let reachable = reply.await.map(|versions| !versions.is_empty());
        checks.push((kind, compatibility(reachable)));
    }
    (checks, check_companion(events, game, primary).await)
}

fn applicable(primary: LoaderKind) -> impl Iterator<Item = LoaderKind> {
    ADJUNCT_KINDS
        .into_iter()
        .filter(move |kind| loader_support::supports_adjunct(primary, *kind))
}

async fn check_companion(
    events: &DesktopEvents,
    game: SharedString,
    primary: LoaderKind,
) -> Compatibility {
    let required = ADJUNCT_KINDS
        .into_iter()
        .any(|kind| loader_support::optifabric_required(primary, kind));
    if !required {
        return Compatibility::Pending;
    }
    let file = launching::optifabric_file(events, game.to_string()).await;
    compatibility(file.map(|file| file.is_some()))
}

pub(super) fn checking(cx: &App) -> SharedString {
    tr(cx, "instances.create.adjunct.checking-compatibility").into()
}

fn compatibility(compatible: Result<bool, impl std::fmt::Display>) -> Compatibility {
    match compatible {
        Ok(true) => Compatibility::Compatible,
        Ok(false) => Compatibility::Incompatible,
        Err(_) => Compatibility::Failed,
    }
}
