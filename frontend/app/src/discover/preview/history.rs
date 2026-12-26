// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Related projects share the catalog origin and restore the invoking drawer or page.

use super::{
    Discover, DiscoverEvent, Output, ProjectOutput, ProjectSummary, ProjectTab, Provider,
    preview::{PreviewDetails, PreviewOrigin, ProjectOrigin},
};
use crate::discover::sidebar::Open;
use axlauncher_ui::{App, Context, ScrollAnchor, ScrollHandle, Window};

/// Keep the catalog state independent of where the project was opened.
pub(super) struct Stash {
    pub(super) output: Option<Output>,
    error: Option<String>,
    pub(super) origin: ProjectOrigin,
    history: Vec<Visit>,
}

struct Visit {
    project: Box<ProjectOutput>,
    tab: ProjectTab,
    scroll: ScrollHandle,
    drawer: bool,
}

impl ProjectOutput {
    fn clear_images(&self, cx: &mut App) {
        if let Ok(Some(document)) = &self.description {
            document.clear_images(cx);
        }
    }
}

impl Discover {
    pub(super) fn release_idle_cache(&mut self, cx: &mut Context<'_, Self>) {
        self.images.clear(cx);
        let stash = self.stashed.as_ref();
        for output in [self.output.as_ref(), stash.and_then(|s| s.output.as_ref())]
            .into_iter()
            .flatten()
        {
            match output {
                Output::Search { images, .. } => images.clear(cx),
                Output::Project(project) => project.clear_images(cx),
            }
        }
        if let Some(PreviewDetails::Ready(project)) = self.preview.as_ref().map(|p| &p.details) {
            project.clear_images(cx);
        }
    }

    /// The projects in result order, including results kept aside by a full page.
    pub(super) fn result_projects(&self) -> &[ProjectSummary] {
        let output = self
            .stashed
            .as_ref()
            .and_then(|stash| stash.output.as_ref())
            .or(self.output.as_ref());
        match output {
            Some(Output::Search { pages, .. }) => pages.projects(),
            _ => &[],
        }
    }

    /// The previewed project's place in the results, by identity.
    pub(super) fn preview_position(&self) -> Option<usize> {
        let preview = self.preview.as_ref()?;
        self.result_projects()
            .iter()
            .position(|project| preview.origin.is(project))
    }

    /// Moves the preview to an adjacent result without closing the drawer.
    pub(super) fn step_preview(
        &mut self,
        forward: bool,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(position) = self.preview_position() else {
            return;
        };
        let next = if forward {
            position.checked_add(1)
        } else {
            position.checked_sub(1)
        };
        let Some(project) = next.and_then(|next| self.result_projects().get(next)) else {
            return;
        };
        let name = super::project_labels::primary_name(project, cx).to_owned();
        let origin = PreviewOrigin::of(project, name);
        self.open_preview(origin, window, cx);
    }

    pub(super) fn catalog_scroll(&self) -> &ScrollHandle {
        match &self.stashed {
            Some(_) => &self.presentation.project_scroll,
            None => self.presentation.scroll(),
        }
    }

    pub(super) fn related_navigation(cx: &Context<'_, Self>) -> Open {
        let view = cx.weak_entity();
        std::rc::Rc::new(move |source, id, window, cx| {
            view.update(cx, |view, cx| view.follow_project(source, id, window, cx))
                .unwrap_or_else(
                    |error| tracing::debug!(%error,"Related project clicked after Discover closed"),
                );
        })
    }

    fn follow_project(
        &mut self,
        source: Provider,
        id: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.pending_page.is_some() {
            return;
        }
        let drawer = self.stashed.is_none();
        if drawer {
            self.expand_preview(window, cx);
        }
        let Some(Output::Project(current)) = &self.output else {
            return;
        };
        if current.project.id == id && current.project.source == source {
            return;
        }
        let Some(Output::Project(project)) = self.output.take() else {
            return;
        };
        // History keeps navigation and parsed text. Only the visible document needs pixels.
        project.clear_images(cx);
        let scroll = self.swap_project_scroll(ScrollHandle::new());
        let visit = Visit {
            project,
            tab: self.tab,
            scroll,
            drawer,
        };
        if let Some(stash) = &mut self.stashed {
            stash.history.push(visit);
        }
        window.focus(&self.focus, cx);
        self.tab = ProjectTab::Description;
        self.project(source, id, window, cx);
    }

    fn swap_project_scroll(&mut self, next: ScrollHandle) -> ScrollHandle {
        self.presentation.versions_anchor = ScrollAnchor::for_handle(next.clone());
        std::mem::replace(&mut self.presentation.project_scroll, next)
    }

    fn previous_project(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<bool> {
        let previous = self.stashed.as_mut()?.history.pop()?;
        self.cancel_lookup();
        self.error = None;
        self.output = Some(Output::Project(previous.project));
        self.tab = previous.tab;
        self.swap_project_scroll(previous.scroll);
        window.focus(&self.focus, cx);
        cx.notify();
        Some(previous.drawer)
    }

    /// Opens the previewed project as a full page, keeping the results aside.
    pub(super) fn expand_preview(&mut self, window: &Window, cx: &mut Context<'_, Self>) {
        let Some(preview) = self.preview.take() else {
            return;
        };
        self.preview_scheduler.cancel_pending();
        self.enter_full_page(ProjectOrigin::Preview(Box::new(preview.origin.clone())), cx);
        match preview.details {
            PreviewDetails::Ready(details) => self.output = Some(Output::Project(details)),
            PreviewDetails::Loading | PreviewDetails::Failed(_) => {
                self.project(preview.origin.source, preview.origin.id, window, cx);
            }
        }
    }

    pub(super) fn enter_full_page(&mut self, origin: ProjectOrigin, cx: &mut Context<'_, Self>) {
        let (output, error) = match self.stashed.take() {
            Some(previous) => (previous.output, previous.error),
            None => (self.output.take(), self.error.take()),
        };
        self.clear_results(cx);
        self.stashed = Some(Stash {
            history: Vec::new(),
            output,
            error,
            origin,
        });
        self.tab = ProjectTab::Description;
        self.presentation
            .project_scroll
            .set_offset(axlauncher_ui::Point::default());
    }

    pub(super) fn is_instance_project(&self) -> bool {
        self.stashed
            .as_ref()
            .is_some_and(|stash| matches!(stash.origin, ProjectOrigin::InstanceContent(_)))
    }

    pub(super) fn restore_catalog(
        &mut self,
        cx: &mut Context<'_, Self>,
    ) -> Option<(ProjectOrigin, Option<Output>)> {
        let stash = self.stashed.take()?;
        let page = self.output.take();
        self.clear_results(cx);
        self.output = stash.output;
        self.error = stash.error;
        Some((stash.origin, page))
    }

    /// Escape can reopen a preview, while an instance link always returns to its list.
    pub(super) fn leave_full_page(
        &mut self,
        reopen: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let reopen = match self.previous_project(window, cx) {
            Some(true) => true,
            Some(false) => return,
            None => reopen,
        };
        let Some((origin, page)) = self.restore_catalog(cx) else {
            return;
        };
        if let ProjectOrigin::InstanceContent(id) = origin {
            cx.emit(DiscoverEvent::ReturnToInstanceContent(id));
            return;
        }
        window.focus(&self.focus, cx);
        let origin = match origin {
            ProjectOrigin::Preview(origin) if reopen => *origin,
            ProjectOrigin::Catalog if self.output.is_none() => return self.submit(window, cx),
            _ => return,
        };
        let details = match page {
            Some(Output::Project(details)) if origin.is(&details.project) => {
                PreviewDetails::Ready(details)
            }
            _ => PreviewDetails::Loading,
        };
        self.show_preview(origin, details, window, cx);
    }
}
