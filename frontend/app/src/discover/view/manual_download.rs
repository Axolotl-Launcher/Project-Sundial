// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Manual download without an instance: choose a game version and loader,
//! see the matching release and its required dependencies, then save one
//! file, every file separately, or every file in one zip.

use std::rc::Rc;

use axlauncher_content_render::ContentImages;
use axlauncher_core::desktop::bootstrap::DataRoot;
use axlauncher_core::desktop::content_catalog::{
    DependencyRequest, Lookup, PageCursor, Provider, Query, ResolvedDependency, VersionFile,
    VersionSummary, bundle_files,
};
use axlauncher_core::desktop::discovery::lookup;
use axlauncher_core::desktop::events::DesktopEvents;
use axlauncher_ui::Context;
use futures::channel::oneshot;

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

type DependencyKey = (String, String, Option<String>);

enum Dependencies {
    Idle,
    Loading {
        marker: Rc<()>,
        /// Leaving Loading cancels the catalog request, even when the dialog closes.
        _cancel: oneshot::Sender<()>,
    },
    Ready(Vec<ResolvedDependency>),
    Failed(String),
}

impl Dependencies {
    fn resolved(&self) -> Option<&[ResolvedDependency]> {
        match self {
            Self::Ready(rows) => Some(rows),
            Self::Idle | Self::Loading { .. } | Self::Failed(_) => None,
        }
    }
}

pub(super) struct ManualDownload {
    events: DesktopEvents,
    paths: Option<DataRoot>,
    provider: Provider,
    project_id: String,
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
    /// The selection deduplicates refreshes. Only the active request can apply a reply.
    resolved_for: Option<DependencyKey>,
    choosing: bool,
}

impl ManualDownload {
    pub(super) fn new(
        provider: Provider,
        project_id: String,
        name: String,
        context: (DesktopEvents, Option<DataRoot>, ContentImages),
    ) -> Self {
        let (events, paths, images) = context;
        Self {
            events,
            paths,
            provider,
            project_id,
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
            choosing: false,
        }
    }

    pub(super) fn load_page(&mut self, cx: &mut Context<'_, Self>) {
        let (sender, cancellation) = oneshot::channel();
        self.loading = Some(sender);
        let query = Query::Versions {
            provider: self.provider,
            project_id: self.project_id.clone(),
            cursor: self.next.clone(),
        };
        let reply = lookup(
            &self.events,
            self.paths.clone(),
            query,
            cancelled(cancellation),
        );
        cx.spawn(async move |view, cx| {
            let result = reply.await.map_err(|error| error.to_string());
            view.update(cx, |view, cx| view.finish_page(result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "versions arrived after the download dialog closed"));
        })
        .detach();
        cx.notify();
    }

    fn finish_page(&mut self, result: Result<Lookup, String>, cx: &mut Context<'_, Self>) {
        if self.loading.take().is_none() {
            return;
        }
        match result {
            Ok(Lookup::Versions(page)) => {
                self.versions.extend(
                    page.items
                        .into_iter()
                        .filter(|version| version.project_id == self.project_id),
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
        if self.busy() {
            return;
        }
        self.game = Some(game);
        self.settle_choices();
        self.refresh_dependencies(cx);
        cx.notify();
    }

    pub(super) fn choose_loader(&mut self, loader: String, cx: &mut Context<'_, Self>) {
        if self.busy() {
            return;
        }
        self.loader = Some(loader);
        self.refresh_dependencies(cx);
        cx.notify();
    }

    fn release_index(&self) -> Option<usize> {
        pick_release(&self.facts(), self.game.as_deref(), self.loader.as_deref())
    }

    /// The newest release for the chosen game version and loader, stable first.
    fn release(&self) -> Option<&VersionSummary> {
        self.versions.get(self.release_index()?)
    }

    /// Resolves the release's required dependencies for the current choices,
    /// ignoring answers for choices the player has since changed.
    fn refresh_dependencies(&mut self, cx: &mut Context<'_, Self>) {
        let Some(index) = self.release_index() else {
            self.dependencies = Dependencies::Idle;
            self.resolved_for = None;
            return;
        };
        let release = &self.versions[index];
        let (game, loader) = (self.game.clone().unwrap_or_default(), self.loader.clone());
        let key = (release.id.clone(), game.clone(), loader.clone());
        let Some((marker, cancellation)) =
            self.begin_dependencies(key, !release.dependencies.is_empty())
        else {
            return;
        };
        let request = DependencyRequest {
            provider: self.provider,
            root: Box::new(self.versions[index].clone()),
            game_version: game,
            loader,
        };
        let reply = lookup(
            &self.events,
            self.paths.clone(),
            Query::Dependencies(request),
            cancelled(cancellation),
        );
        cx.spawn(async move |view, cx| {
            let result = reply.await.map_err(|error| error.to_string());
            view.update(cx, |view, cx| view.finish_dependencies(&marker, result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "dependencies arrived after the download dialog closed"));
        })
        .detach();
    }

    fn begin_dependencies(
        &mut self,
        key: DependencyKey,
        required: bool,
    ) -> Option<(Rc<()>, oneshot::Receiver<()>)> {
        if self.resolved_for.as_ref() == Some(&key) {
            return None;
        }
        self.resolved_for = Some(key);
        if !required {
            self.dependencies = Dependencies::Ready(Vec::new());
            return None;
        }
        // Returning to an earlier choice must not accept its already queued reply.
        let marker = Rc::new(());
        let (sender, cancellation) = oneshot::channel();
        self.dependencies = Dependencies::Loading {
            marker: marker.clone(),
            _cancel: sender,
        };
        Some((marker, cancellation))
    }

    fn finish_dependencies(
        &mut self,
        marker: &Rc<()>,
        result: Result<Lookup, String>,
        cx: &mut Context<'_, Self>,
    ) {
        if !matches!(
            &self.dependencies,
            Dependencies::Loading { marker: current, .. } if Rc::ptr_eq(current, marker)
        ) {
            return;
        }
        self.dependencies = match result {
            Ok(Lookup::Dependencies(resolved)) => Dependencies::Ready(resolved),
            Ok(_) => Dependencies::Failed(crate::i18n::tr(cx, "discover.invalid-result").into()),
            Err(error) => Dependencies::Failed(error),
        };
        cx.notify();
    }

    fn files(&self) -> Option<Vec<VersionFile>> {
        bundle_files(self.release()?, self.dependencies.resolved()?)
    }

    fn can_save(&self) -> bool {
        self.loading.is_none() && self.paths.is_some() && !self.busy()
    }

    /// GPUI keeps the body mounted during the dialog's exit animation.
    pub(super) fn dismiss(&mut self, _: &mut Context<'_, Self>) {
        self.loading = None;
        self.choosing = false;
        if matches!(self.dependencies, Dependencies::Loading { .. }) {
            self.dependencies = Dependencies::Idle;
            self.resolved_for = None;
        }
    }

    pub(super) fn busy(&self) -> bool {
        self.choosing
    }
}

async fn cancelled(signal: oneshot::Receiver<()>) {
    match signal.await {
        Ok(()) | Err(oneshot::Canceled) => (),
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/discover/view/manual_download.rs"]
mod tests;
