// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The floating project preview. Opening a project never changes the target,
//! the pending list or installed files, and the results stay mounted behind it.

use axlauncher_core::desktop::content_catalog::{Lookup, ProjectSummary, Provider};
use axlauncher_core::desktop::discovery::lookup;
use axlauncher_scheduler::UiKey;
use axlauncher_ui::{Context, ScrollHandle, Window};
use futures::channel::oneshot;

use super::{Discover, DiscoverEvent, InstanceId, Output, ProjectOutput, ProjectTab};
use crate::ui_scheduler::submit_latest_window_reply;

const PREVIEW: UiKey = "discover.preview";

#[derive(Clone, Copy)]
pub(super) enum PageChange {
    Expand,
    Back,
    Drawer,
}

/// The project a preview shows, by provider identity and its place in the results.
#[derive(Clone)]
pub(super) struct PreviewOrigin {
    pub(super) source: Provider,
    pub(super) id: String,
    pub(super) name: String,
    pub(super) summary: Option<ProjectSummary>,
}

impl PreviewOrigin {
    pub(super) fn of(project: &ProjectSummary, name: String) -> Self {
        Self {
            source: project.source,
            id: project.id.clone(),
            name,
            summary: Some(project.clone()),
        }
    }

    pub(super) fn is(&self, project: &ProjectSummary) -> bool {
        self.identifies(project.source, &project.id, project.counterpart.as_ref())
    }

    /// Whether this is the project with `id` on `source`, or its confirmed equivalent.
    fn identifies(
        &self,
        source: Provider,
        id: &str,
        counterpart: Option<&(Provider, String)>,
    ) -> bool {
        (self.source == source && self.id == id)
            || counterpart.is_some_and(|(source, id)| *source == self.source && *id == self.id)
    }
}

pub(super) enum PreviewDetails {
    Loading,
    Ready(Box<ProjectOutput>),
    Failed(String),
}

pub(super) struct Preview {
    pub(super) origin: PreviewOrigin,
    pub(super) details: PreviewDetails,
    /// True while the exit motion plays; the preview is dropped when it ends.
    pub(super) closing: bool,
    /// Marks a press on a result, which replaces the preview instead of closing it.
    pub(super) keep_open: bool,
    /// Whether the drawer lists instances to install the project into.
    pub(super) picking: bool,
    /// Dropping the sender cancels the lookup for a project no longer shown.
    cancel: Option<oneshot::Sender<()>>,
}

pub(super) enum ProjectOrigin {
    Catalog,
    Preview(Box<PreviewOrigin>),
    InstanceContent(InstanceId),
}

/// Keep the catalog state independent of where the project was opened.
pub(super) struct Stash {
    pub(super) output: Option<Output>,
    error: Option<String>,
    pub(super) origin: ProjectOrigin,
}

impl Discover {
    pub(super) fn open_preview(
        &mut self,
        origin: PreviewOrigin,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(preview) = &mut self.preview
            && preview.origin.source == origin.source
            && preview.origin.id == origin.id
        {
            preview.closing = false;
            preview.keep_open = false;
            cx.notify();
            return;
        }
        self.show_preview(origin, PreviewDetails::Loading, window, cx);
    }

    fn show_preview(
        &mut self,
        origin: PreviewOrigin,
        details: PreviewDetails,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        let loading = matches!(details, PreviewDetails::Loading);
        self.preview = Some(Preview {
            origin,
            details,
            closing: false,
            keep_open: false,
            picking: false,
            cancel: None,
        });
        if loading {
            self.load_preview(window, cx);
        }
        cx.notify();
    }

    pub(super) fn retry_preview(&mut self, window: &Window, cx: &mut Context<'_, Self>) {
        if let Some(preview) = &mut self.preview {
            preview.details = PreviewDetails::Loading;
            self.load_preview(window, cx);
            cx.notify();
        }
    }

    fn load_preview(&mut self, window: &Window, cx: &mut Context<'_, Self>) {
        let Some(preview) = &mut self.preview else {
            return;
        };
        let (sender, cancellation) = oneshot::channel();
        preview.cancel = Some(sender);
        let cancelled = async move {
            match cancellation.await {
                Ok(()) | Err(oneshot::Canceled) => (),
            }
        };
        let (source, id) = (preview.origin.source, preview.origin.id.clone());
        let query = self.project_query(source, id.clone());
        let reply = lookup(&self.events, self.paths.clone(), query, cancelled);
        submit_latest_window_reply(
            &self.preview_scheduler,
            PREVIEW,
            reply,
            move |view, response, _, cx| view.finish_preview(source, &id, response, cx),
            window,
            cx,
        );
    }

    fn finish_preview(
        &mut self,
        source: Provider,
        id: &str,
        response: Result<Lookup, axlauncher_core::desktop::discovery::LookupError>,
        cx: &mut Context<'_, Self>,
    ) {
        // A late answer for a project the player has moved past is ignored.
        let current = self
            .preview
            .as_ref()
            .is_some_and(|preview| preview.origin.source == source && preview.origin.id == id);
        if !current {
            return;
        }
        let known = self
            .preview
            .as_ref()
            .and_then(|preview| preview.origin.summary.clone());
        let details = match response {
            Ok(Lookup::Project(details)) => {
                let mut output = self.project_output(*details, cx);
                fill_missing(&mut output.project, known.as_ref());
                PreviewDetails::Ready(Box::new(output))
            }
            Ok(_) => PreviewDetails::Failed(crate::i18n::tr(cx, "discover.invalid-result").into()),
            Err(error) => PreviewDetails::Failed(error.to_string()),
        };
        if let Some(preview) = &mut self.preview {
            preview.details = details;
            preview.cancel = None;
        }
        cx.notify();
    }

    /// Starts the drawer's exit motion; the preview is dropped once it ends.
    pub(super) fn close_preview(&mut self, cx: &mut Context<'_, Self>) {
        if cx.reduce_motion() {
            self.dismiss_preview(cx);
            return;
        }
        let Some(preview) = &mut self.preview else {
            return;
        };
        if preview.closing {
            return;
        }
        preview.closing = true;
        cx.notify();
    }

    /// A new selection can reopen the drawer before the deferred cleanup runs.
    pub(super) fn drop_closed_preview(&mut self, cx: &mut Context<'_, Self>) {
        if self.preview.as_ref().is_some_and(|preview| preview.closing) {
            self.dismiss_preview(cx);
        }
    }

    /// Closes the drawer after a press outside it, unless the press landed on a
    /// result (which replaces the preview) or a native chooser owns the moment.
    pub(super) fn dismiss_outside(&mut self, cx: &mut Context<'_, Self>) {
        let Some(preview) = &mut self.preview else {
            return;
        };
        if std::mem::take(&mut preview.keep_open) || self.choosing_file {
            return;
        }
        self.close_preview(cx);
    }

    /// Drops the preview at once, for changes that invalidate what it shows.
    pub(super) fn dismiss_preview(&mut self, cx: &mut Context<'_, Self>) {
        if self.preview.take().is_some() {
            self.preview_scheduler.cancel_pending();
            cx.notify();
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

/// Keeps what the search result already showed when the project lookup
/// omits it; the search index reports authors and covers the lookup may not.
fn fill_missing(project: &mut ProjectSummary, known: Option<&ProjectSummary>) {
    let Some(known) = known else {
        return;
    };
    if project.icon_url.is_none() {
        project.icon_url.clone_from(&known.icon_url);
    }
    if project.cover_url.is_none() {
        project.cover_url.clone_from(&known.cover_url);
    }
    if project.author.is_none() {
        project.author.clone_from(&known.author);
    }
    project.downloads = project.downloads.or(known.downloads);
    project.follows = project.follows.or(known.follows);
}

#[cfg(test)]
#[path = "../../../../tests/frontend/app/src/discover/preview.rs"]
mod tests;
