// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Manual download without an instance: choose a game version and loader,
//! see the matching release and its required dependencies, then save one
//! file, every file separately, or every file in one zip.

use std::path::PathBuf;

use axlauncher_content_render::ContentImages;
use axlauncher_core::desktop::bootstrap::DataRoot;
use axlauncher_core::desktop::content_catalog::{
    DependencyRelease, DependencyRequest, Lookup, PageCursor, ProjectSummary, Query,
    ResolvedDependency, SaveReport, VersionFile, VersionSummary,
};
use axlauncher_core::desktop::discovery::lookup;
use axlauncher_core::desktop::events::DesktopEvents;
use axlauncher_ui::{Context, WeakEntity};
use futures::channel::oneshot;

use super::Discover;

#[path = "manual_download/choices.rs"]
mod choices;
#[path = "manual_download/menus.rs"]
mod menus;
#[path = "manual_download/save.rs"]
mod save;
#[path = "manual_download/view.rs"]
mod view;

use choices::ReleaseFacts;
use choices::{default_game, game_choices, loader_choices, pick_release};

/// Release pages read in the background so the version choices are complete.
const MAX_PAGES: usize = 6;

pub(super) enum Dependencies {
    Idle,
    Loading,
    Ready(Vec<ResolvedDependency>),
    Failed(String),
}

pub(super) enum SaveState {
    Idle,
    Choosing,
    Saving,
    Saved(SaveReport),
    SavedFile(PathBuf),
    Failed(String),
}

pub(super) struct ManualDownload {
    discover: WeakEntity<Discover>,
    events: DesktopEvents,
    paths: Option<DataRoot>,
    project: ProjectSummary,
    name: String,
    images: ContentImages,
    versions: Vec<VersionSummary>,
    next: Option<PageCursor>,
    pages: usize,
    loading: Option<oneshot::Sender<()>>,
    error: Option<String>,
    game: Option<String>,
    loader: Option<String>,
    dependencies: Dependencies,
    /// The release, game version and loader the dependencies were resolved for.
    resolved_for: Option<(String, String, String)>,
    save: SaveState,
}

impl ManualDownload {
    pub(super) fn new(
        discover: WeakEntity<Discover>,
        project: ProjectSummary,
        name: String,
        context: (DesktopEvents, Option<DataRoot>, ContentImages),
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let (events, paths, images) = context;
        let mut view = Self {
            discover,
            events,
            paths,
            project,
            name,
            images,
            versions: Vec::new(),
            next: None,
            pages: 0,
            loading: None,
            error: None,
            game: None,
            loader: None,
            dependencies: Dependencies::Idle,
            resolved_for: None,
            save: SaveState::Idle,
        };
        view.load_page(cx);
        view
    }

    fn load_page(&mut self, cx: &mut Context<'_, Self>) {
        let (sender, cancellation) = oneshot::channel();
        self.loading = Some(sender);
        let query = Query::Versions {
            provider: self.project.source,
            project_id: self.project.id.clone(),
            cursor: self.next.clone(),
        };
        let reply = lookup(&self.events, self.paths.clone(), query, async move {
            match cancellation.await {
                Ok(()) | Err(oneshot::Canceled) => (),
            }
        });
        cx.spawn(async move |view, cx| {
            let result = reply.await.map_err(|error| error.to_string());
            view.update(cx, |view, cx| view.finish_page(result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "versions arrived after the download dialog closed"));
        })
        .detach();
        cx.notify();
    }

    fn finish_page(&mut self, result: Result<Lookup, String>, cx: &mut Context<'_, Self>) {
        self.loading = None;
        match result {
            Ok(Lookup::Versions(page)) => {
                let project = self.project.id.clone();
                self.versions.extend(
                    page.items
                        .into_iter()
                        .filter(|version| version.project_id == project),
                );
                self.next = page.next;
                self.pages += 1;
            }
            Ok(_) => self.error = Some(crate::i18n::tr(cx, "discover.invalid-result").into()),
            Err(error) => self.error = Some(error),
        }
        self.settle_choices();
        if self.error.is_none() && self.next.is_some() && self.pages < MAX_PAGES {
            self.load_page(cx);
        }
        self.refresh_dependencies(cx);
        cx.notify();
    }

    fn facts(&self) -> Vec<ReleaseFacts<'_>> {
        self.versions.iter().map(ReleaseFacts::of).collect()
    }

    /// Game versions in catalog order, newest releases first.
    pub(super) fn game_versions(&self) -> Vec<String> {
        game_choices(&self.facts())
    }

    /// Loaders that publish a release for the chosen game version.
    pub(super) fn loaders(&self) -> Vec<String> {
        loader_choices(&self.facts(), self.game.as_deref())
    }

    /// Keeps the choices valid as pages arrive: the newest stable release
    /// decides the default game version, and its loader the default loader.
    fn settle_choices(&mut self) {
        let facts = self.facts();
        let games = game_choices(&facts);
        let game = self
            .game
            .clone()
            .filter(|game| games.contains(game))
            .or_else(|| default_game(&facts));
        let loaders = loader_choices(&facts, game.as_deref());
        let loader = self
            .loader
            .clone()
            .filter(|loader| loaders.contains(loader))
            .or_else(|| loaders.into_iter().next());
        (self.game, self.loader) = (game, loader);
    }

    pub(super) fn choose_game(&mut self, game: String, cx: &mut Context<'_, Self>) {
        self.game = Some(game);
        self.settle_choices();
        self.refresh_dependencies(cx);
        cx.notify();
    }

    pub(super) fn choose_loader(&mut self, loader: String, cx: &mut Context<'_, Self>) {
        self.loader = Some(loader);
        self.refresh_dependencies(cx);
        cx.notify();
    }

    /// The newest release for the chosen game version and loader, stable first.
    pub(super) fn release(&self) -> Option<&VersionSummary> {
        let index = pick_release(&self.facts(), self.game.as_deref(), self.loader.as_deref())?;
        self.versions.get(index)
    }

    /// Resolves the release's required dependencies for the current choices,
    /// ignoring answers for choices the player has since changed.
    fn refresh_dependencies(&mut self, cx: &mut Context<'_, Self>) {
        let Some(release) = self.release().cloned() else {
            self.dependencies = Dependencies::Idle;
            self.resolved_for = None;
            return;
        };
        let (game, loader) = (self.game.clone().unwrap_or_default(), self.loader.clone());
        let key = (
            release.id.clone(),
            game.clone(),
            loader.clone().unwrap_or_default(),
        );
        if self.resolved_for.as_ref() == Some(&key) {
            return;
        }
        self.resolved_for = Some(key.clone());
        if release.dependencies.is_empty() {
            self.dependencies = Dependencies::Ready(Vec::new());
            return;
        }
        self.dependencies = Dependencies::Loading;
        let request = DependencyRequest {
            provider: self.project.source,
            dependencies: release.dependencies,
            game_version: game,
            loader,
        };
        let reply = lookup(
            &self.events,
            self.paths.clone(),
            Query::Dependencies(request),
            std::future::pending(),
        );
        cx.spawn(async move |view, cx| {
            let result = reply.await.map_err(|error| error.to_string());
            view.update(cx, |view, cx| view.finish_dependencies(&key, result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "dependencies arrived after the download dialog closed"));
        })
        .detach();
    }

    fn finish_dependencies(
        &mut self,
        key: &(String, String, String),
        result: Result<Lookup, String>,
        cx: &mut Context<'_, Self>,
    ) {
        if self.resolved_for.as_ref() != Some(key) {
            return;
        }
        self.dependencies = match result {
            Ok(Lookup::Dependencies(resolved)) => Dependencies::Ready(resolved),
            Ok(_) => Dependencies::Failed(crate::i18n::tr(cx, "discover.invalid-result").into()),
            Err(error) => Dependencies::Failed(error),
        };
        cx.notify();
    }

    /// The release's file followed by each compatible dependency's file.
    pub(super) fn files(&self) -> Vec<VersionFile> {
        let dependencies = match &self.dependencies {
            Dependencies::Ready(resolved) => resolved.as_slice(),
            Dependencies::Idle | Dependencies::Loading | Dependencies::Failed(_) => &[],
        };
        self.release()
            .into_iter()
            .chain(
                dependencies
                    .iter()
                    .filter_map(|dependency| match &dependency.release {
                        DependencyRelease::Compatible(version) => Some(version),
                        DependencyRelease::Unavailable | DependencyRelease::Failed(_) => None,
                    }),
            )
            .filter_map(primary_file)
            .collect()
    }

    pub(super) fn busy(&self) -> bool {
        matches!(self.save, SaveState::Choosing | SaveState::Saving)
    }
}

/// The file a release is downloaded as, when the catalog offers a direct link.
pub(super) fn primary_file(version: &VersionSummary) -> Option<VersionFile> {
    version
        .files
        .iter()
        .find(|file| file.is_primary())
        .or_else(|| version.files.first())
        .filter(|file| file.download_available())
        .cloned()
}

#[cfg(test)]
#[path = "../../../../tests/frontend/app/src/discover/manual_download.rs"]
mod tests;
