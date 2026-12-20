// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Search, project and version replies for Discover.

use axlauncher_core::desktop::content_catalog::{
    Lookup, Page, PageCursor, ProjectDetails, Query, VersionSummary,
};
use axlauncher_core::desktop::discovery::{LookupError, release_unused_names};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{Context, Window};

use super::pagination::{PageTurn, Pages, SearchBatch};
use super::{
    Discover, Output, ProjectKind, ProjectOutput, ProjectTab, SearchOrder, project_content, tr,
};

impl Discover {
    pub(super) fn release_idle_cache(&mut self, cx: &mut Context<'_, Self>) {
        cx.background_spawn(async { release_unused_names() })
            .detach();
        self.images = self.renderer.images(cx);
        let results = self
            .stashed
            .as_mut()
            .and_then(|stash| stash.output.as_mut())
            .or(self.output.as_mut());
        if let Some(Output::Search { images, .. }) = results {
            *images = self.renderer.images(cx);
        }
    }

    pub(super) fn finish(
        &mut self,
        response: Result<Lookup, LookupError>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(request) = self.request.take() else {
            return;
        };
        let target = std::mem::take(&mut self.page_turn).loading();
        match (response, target) {
            (Ok(result), target) => self.show_results(request.query, result, target, window, cx),
            (Err(error), Some(number)) => {
                self.page_turn = PageTurn::Failed(number, error.to_string())
            }
            (Err(error), None) => self.error = Some(error.to_string()),
        }
    }

    fn show_results(
        &mut self,
        query: Query,
        result: Lookup,
        target: Option<usize>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match (query, result, target) {
            (
                Query::Search { .. },
                Lookup::Search {
                    page,
                    sources,
                    total,
                    offset,
                    number,
                },
                Some(target),
            ) => self.append_search_page(
                SearchBatch {
                    items: page.items,
                    sources,
                    total,
                    offset,
                },
                page.next,
                number,
                target,
                window,
                cx,
            ),
            (
                Query::Search {
                    term, kind, order, ..
                },
                Lookup::Search {
                    page,
                    sources,
                    total,
                    offset,
                    ..
                },
                None,
            ) => {
                let batch = SearchBatch {
                    items: page.items,
                    sources,
                    total,
                    offset,
                };
                self.show_search(term, kind, order, Pages::new(batch, page.next), cx);
            }
            (Query::Project { .. }, Lookup::Project(project), _) => self.show_project(*project, cx),
            (Query::Versions { cursor, .. }, Lookup::Versions(versions), _) => {
                self.show_version_page(versions, cursor.is_some(), window, cx)
            }
            _ => self.error = Some(tr(cx, "discover.invalid-result").into()),
        }
    }

    fn show_search(
        &mut self,
        term: String,
        kind: ProjectKind,
        order: SearchOrder,
        pages: Pages<SearchBatch>,
        cx: &mut Context<'_, Self>,
    ) {
        self.stashed = None;
        self.output = Some(Output::Search {
            term,
            kind,
            order,
            pages: Box::new(pages),
            images: self.renderer.images(cx),
        });
        self.search_page_changed(cx);
    }

    fn append_search_page(
        &mut self,
        batch: SearchBatch,
        next: Option<PageCursor>,
        number: usize,
        target: usize,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(Output::Search { pages, images, .. }) = &mut self.output else {
            return;
        };
        let page = pages.number();
        self.page_turn = pages.receive(number, target, batch, next);
        if let Some(target) = self.page_turn.loading() {
            self.request_page(target, window, cx);
            return;
        }
        if page == pages.number() {
            return;
        }
        *images = self.renderer.images(cx);
        self.search_page_changed(cx);
    }

    fn show_version_page(
        &mut self,
        versions: Page<VersionSummary>,
        append: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(Output::Project(project)) = &mut self.output else {
            return;
        };
        if append
            && versions.items.is_empty()
            && let Ok(pages) = &mut project.versions
        {
            self.page_turn = pages.skip_empty(versions.next);
            return;
        }
        if append && let Ok(pages) = &mut project.versions {
            pages.append(versions.items, versions.next);
        } else {
            project.versions = Ok(Pages::new(versions.items, versions.next));
        }
        if self.tab == ProjectTab::Versions {
            self.presentation.versions_anchor.scroll_to(window, cx);
        }
    }

    pub(super) fn select_tab(&mut self, index: &usize, _: &mut Window, cx: &mut Context<'_, Self>) {
        self.tab = if *index == 0 {
            ProjectTab::Description
        } else {
            ProjectTab::Versions
        };
        cx.notify();
    }

    fn show_project(&mut self, details: ProjectDetails, cx: &mut Context<'_, Self>) {
        let switching = matches!(&self.output, Some(Output::Project(previous))
            if previous.project.counterpart.as_ref().is_some_and(|(source, id)|
                *source == details.project.source && *id == details.project.id));
        if !switching {
            self.tab = ProjectTab::Description;
            self.presentation
                .project_scroll
                .set_offset(axlauncher_ui::Point::default());
        }
        self.output = Some(Output::Project(Box::new(self.project_output(details, cx))));
    }

    pub(super) fn project_output(
        &self,
        details: ProjectDetails,
        cx: &mut Context<'_, Self>,
    ) -> ProjectOutput {
        let description = details
            .description
            .map(|description| project_content::document(&self.renderer, description, cx));
        ProjectOutput {
            project: details.project,
            profile: details.profile,
            counterpart: details.counterpart,
            description,
            versions: details
                .versions
                .map(|page| Pages::new(page.items, page.next)),
        }
    }
}
