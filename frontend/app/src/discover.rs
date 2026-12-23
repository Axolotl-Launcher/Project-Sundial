// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Request and result state for the Discover page.

use axlauncher_content_render::{ContentDocument, ContentImages, ContentRenderer};
use axlauncher_core::desktop::bootstrap::DataRoot;
use axlauncher_core::desktop::content_catalog::{
    LocalSuggestion, ProjectKind, ProjectSummary, Provider, Query, SearchOrder, SearchScope,
    VersionSummary,
};
use axlauncher_core::desktop::discovery::{release_unused_names, suggest};
use axlauncher_core::desktop::events::DesktopEvents;
use axlauncher_core::desktop::instance_model::InstanceId;
use axlauncher_scheduler::{FrontendScheduler, UiKey};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Context, Entity, FocusHandle, InputEvent, InputState, ScrollHandle, Task, Window,
};
use futures::channel::oneshot;

use crate::i18n::tr;
use crate::project_content::{self, provider_label};
use crate::ui_scheduler::{submit_latest_window_reply, ui_scheduler};

mod checkout;
mod download;
#[path = "discover/preview/history.rs"]
mod history;
mod instance;
#[path = "discover/toolbar/kind_picker.rs"]
mod kind_picker;
mod modpack;
mod output;
pub(crate) use instance::{InstanceChoice, InstanceSearch};
pub(crate) use modpack::{DiscoverEvent, LinkedPack};
mod pagination;
mod presentation;
mod preview;
mod project_icon;
mod project_labels;
#[path = "discover/toolbar/scope.rs"]
mod scope;
mod selection;
mod sidebar;
#[path = "discover/toolbar/target.rs"]
mod target;
mod toolbar;
mod view;

const LOOKUP: UiKey = "discover.lookup";
const SUGGESTIONS: UiKey = "discover.suggestions";
const CACHE_GRACE: std::time::Duration = std::time::Duration::from_secs(30);

#[derive(Clone, Copy, PartialEq, Eq)]
enum ProjectTab {
    Description,
    Versions,
}

struct PendingLookup {
    query: Query,
    /// Dropping the sender cancels the catalog request.
    _cancel: oneshot::Sender<()>,
}

pub(super) struct Discover {
    paths: Option<DataRoot>,
    events: DesktopEvents,
    scope: SearchScope,
    kind_picker: kind_picker::KindPicker,
    order: SearchOrder,
    tab: ProjectTab,
    input: Entity<InputState>,
    renderer: ContentRenderer,
    /// Icons and covers for the preview and the pending list, kept across frames
    /// so their loads can finish.
    images: ContentImages,
    idle_release: Option<Task<()>>,
    request: Option<PendingLookup>,
    page_turn: pagination::PageTurn,
    scheduler: FrontendScheduler,
    inventory_scheduler: FrontendScheduler,
    context: instance::DiscoverContext,
    cart: crate::content_cart::ContentCart,
    cart_filter: Entity<InputState>,
    choices: Vec<InstanceChoice>,
    content_service: Option<axlauncher_core::desktop::content::DesktopContent>,
    output: Option<Output>,
    error: Option<String>,
    choosing_file: bool,
    suggestions: Vec<LocalSuggestion>,
    linked_packs: Vec<LinkedPack>,
    presentation: presentation::Presentation,
    preview: Option<preview::Preview>,
    open_related: sidebar::Open,
    pending_page: Option<preview::PageChange>,
    preview_scheduler: FrontendScheduler,
    /// Search results kept aside while a project is open as a full page.
    stashed: Option<history::Stash>,
    /// The install review grown out of the capsule, while it is shown.
    checkout: Option<checkout::Checkout>,
    focus: FocusHandle,
}

enum Output {
    Search {
        term: String,
        kind: ProjectKind,
        order: SearchOrder,
        pages: Box<pagination::Pages<pagination::SearchBatch>>,
        images: ContentImages,
    },
    Project(Box<ProjectOutput>),
}

struct ProjectOutput {
    related: sidebar::Related,
    safety: Option<Entity<sidebar::Safety>>,
    project: ProjectSummary,
    profile: axlauncher_core::desktop::content_catalog::ProjectProfile,
    counterpart: Option<ProjectSummary>,
    description: Result<Option<ContentDocument>, String>,
    versions: Result<pagination::Pages<Vec<VersionSummary>>, String>,
}

impl Discover {
    pub(super) fn new(
        paths: Option<DataRoot>,
        events: DesktopEvents,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr(cx, "discover.search-placeholder"))
        });
        cx.subscribe_in(&input, window, Self::input_event).detach();
        let scope = SearchScope::All;
        let renderer = project_content::renderer();
        let images = renderer.images(cx);
        Self {
            paths,
            events,
            scope,
            kind_picker: Self::new_kind_picker(scope, window, cx),
            order: SearchOrder::Automatic,
            tab: ProjectTab::Description,
            input,
            renderer,
            images,
            idle_release: None,
            request: None,
            page_turn: pagination::PageTurn::Idle,
            scheduler: ui_scheduler(cx),
            inventory_scheduler: ui_scheduler(cx),
            context: instance::DiscoverContext::Catalog,
            cart: crate::content_cart::ContentCart::default(),
            cart_filter: Self::new_cart_filter(window, cx),
            choices: Vec::new(),
            content_service: None,
            output: None,
            error: None,
            choosing_file: false,
            suggestions: Vec::new(),
            linked_packs: Vec::new(),
            presentation: presentation::Presentation::new(ScrollHandle::new()),
            preview: None,
            open_related: Self::related_navigation(cx),
            pending_page: None,
            preview_scheduler: ui_scheduler(cx),
            stashed: None,
            checkout: None,
            focus: cx.focus_handle(),
        }
    }

    pub(super) fn set_paths(&mut self, paths: Option<DataRoot>, cx: &mut Context<'_, Self>) {
        let changed = match (self.paths.as_ref(), paths.as_ref()) {
            (Some(previous), Some(current)) => !previous.same_content_scope(current),
            (None, None) => false,
            _ => true,
        };
        self.paths = paths;
        if changed {
            self.linked_packs.clear();
            self.open_catalog(cx);
            self.clear_results(cx);
        }
    }

    fn set_scope(&mut self, scope: SearchScope, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.scope = scope;
        self.refresh_kind_picker(window, cx);
    }

    fn select_sort(&mut self, index: &usize, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some((order, _)) = sort_options()
            .nth(*index)
            .filter(|(order, _)| *order != self.order)
        else {
            return;
        };
        self.order = order;
        self.clear_results(cx);
        self.submit(window, cx);
    }

    fn release_idle_cache(&mut self, cx: &mut Context<'_, Self>) {
        cx.background_spawn(async { release_unused_names() })
            .detach();
        self.images.clear(cx);
        let results = self
            .stashed
            .as_ref()
            .and_then(|stash| stash.output.as_ref())
            .or(self.output.as_ref());
        if let Some(Output::Search { images, .. }) = results {
            images.clear(cx);
        }
    }

    fn clear_results(&mut self, cx: &mut Context<'_, Self>) {
        self.cancel_lookup();
        self.dismiss_preview(cx);
        self.pending_page = None;
        self.stashed = None;
        self.output = None;
        self.error = None;
        self.suggestions.clear();
        cx.notify();
    }

    fn input_event(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::Change) {
            self.schedule_suggestions(window, cx);
        }
        if matches!(
            event,
            InputEvent::PressEnter {
                secondary: false,
                shift: false
            }
        ) {
            self.submit(window, cx);
        }
    }

    fn schedule_suggestions(&mut self, window: &Window, cx: &mut Context<'_, Self>) {
        if self.request.is_some() || self.scope == SearchScope::Only(Provider::BbsMc) {
            return;
        }
        let query = self.input.read(cx).value();
        self.suggestions.clear();
        cx.notify();
        let reply = suggest(
            &self.events,
            self.paths.clone(),
            self.scope,
            query.to_string(),
        );
        submit_latest_window_reply(
            &self.scheduler,
            SUGGESTIONS,
            reply,
            |view, result, _, _| match result {
                Ok(suggestions) => view.suggestions = suggestions,
                Err(error) => tracing::debug!(%error, "could not read content suggestions"),
            },
            window,
            cx,
        );
    }

    fn submit(&mut self, window: &Window, cx: &mut Context<'_, Self>) {
        if self.request.is_some() || (self.instance_search().is_some() && self.target().is_none()) {
            return;
        }
        self.start(self.input_query(cx), window, cx);
    }

    fn cancel(&mut self, cx: &mut Context<'_, Self>) {
        self.cancel_lookup();
        cx.notify();
    }

    fn cancel_lookup(&mut self) {
        self.request = None;
        self.page_turn = pagination::PageTurn::Idle;
        self.scheduler.cancel_pending();
    }

    fn search_page_changed(&mut self, cx: &mut Context<'_, Self>) {
        self.dismiss_preview(cx);
        self.presentation.scroll_to_top();
        cx.notify();
    }

    fn loading_project(&self) -> bool {
        self.request
            .as_ref()
            .is_some_and(|request| matches!(request.query, Query::Project { .. }))
    }

    fn input_query(&self, cx: &axlauncher_ui::App) -> Query {
        Query::Search {
            scope: self.scope,
            target: None,
            term: self.input.read(cx).value().trim().to_owned(),
            kind: self.kind(cx),
            order: self.order,
            cursor: None,
        }
    }

    fn start(&mut self, mut query: Query, window: &Window, cx: &mut Context<'_, Self>) {
        self.scheduler.cancel_pending();
        self.page_turn = pagination::PageTurn::Idle;
        self.suggestions.clear();
        if let Query::Search { target, kind, .. } = &mut query
            && let Some(instance_kind) = self
                .target()
                .and_then(|(destination, _)| ProjectKind::for_resource(*destination))
        {
            *target = self.search_target().map(|(_, target)| target.clone());
            *kind = instance_kind;
        }
        self.error = None;
        let (sender, cancellation) = oneshot::channel();
        self.request = Some(PendingLookup {
            query: query.clone(),
            _cancel: sender,
        });
        let cancelled = async move {
            match cancellation.await {
                Ok(()) | Err(oneshot::Canceled) => (),
            }
        };
        let reply = query::lookup_page(self.events.clone(), self.paths.clone(), query, cancelled);
        submit_latest_window_reply(&self.scheduler, LOOKUP, reply, Self::finish, window, cx);
        cx.notify();
    }

    fn project_query(&self, provider: Provider, key: String) -> Query {
        Query::Project {
            provider,
            key,
            kind: None,
            preview_target: self.search_target().map(|(_, target)| target.clone()),
        }
    }

    /// Instance content links address the project directly, independently of the search field.
    pub(crate) fn open_project(
        &mut self,
        provider: Provider,
        key: String,
        instance: Option<InstanceId>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        use preview::ProjectOrigin;

        self.idle_release = None;
        self.open_catalog(cx);
        let origin = instance.map_or(ProjectOrigin::Catalog, ProjectOrigin::InstanceContent);
        self.enter_full_page(origin, cx);
        window.focus(&self.focus, cx);
        self.project(provider, key, window, cx);
    }

    fn project(
        &mut self,
        provider: Provider,
        key: String,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.start(self.project_query(provider, key), window, cx);
    }
}

#[path = "discover/query.rs"]
mod query;
use query::sort_options;

#[cfg(test)]
#[path = "../../../tests/frontend/app/src/discover.rs"]
mod tests;
