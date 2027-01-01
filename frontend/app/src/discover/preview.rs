// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::content_catalog::{Lookup, ProjectSummary, Provider};
use axlauncher_core::desktop::discovery::lookup;
use axlauncher_scheduler::UiKey;
use axlauncher_ui::{Context, ScrollHandle, Window};
use futures::channel::oneshot;

use super::{Discover, InstanceId, ProjectOutput};
use crate::ui_scheduler::submit_latest_window_reply;

const PREVIEW: UiKey = "discover.preview";

#[derive(Clone, Copy)]
pub(super) enum PageChange {
    Expand,
    Back,
    Drawer,
}

#[derive(Clone)]
pub(super) struct PreviewOrigin {
    pub(super) scroll: ScrollHandle,
    pub(super) source: Provider,
    pub(super) id: String,
    pub(super) name: String,
    pub(super) summary: Option<ProjectSummary>,
}

impl PreviewOrigin {
    pub(super) fn of(project: &ProjectSummary, name: String) -> Self {
        Self {
            scroll: ScrollHandle::new(),
            source: project.source,
            id: project.id.clone(),
            name,
            summary: Some(project.clone()),
        }
    }

    pub(super) fn is(&self, project: &ProjectSummary) -> bool {
        self.identifies(project.source, &project.id, project.counterpart.as_ref())
    }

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
    pub(super) closing: bool,
    pub(super) keep_open: bool,
    pub(super) picking: bool,
    cancel: Option<oneshot::Sender<()>>,
}

pub(super) enum ProjectOrigin {
    Catalog,
    Preview(Box<PreviewOrigin>),
    InstanceContent(InstanceId),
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

    pub(super) fn show_preview(
        &mut self,
        origin: PreviewOrigin,
        details: PreviewDetails,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.dismiss_preview(cx);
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

    pub(super) fn close_preview(&mut self, cx: &mut Context<'_, Self>) {
        if axlauncher_ui::mode::reduced_motion(cx) {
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

    pub(super) fn drop_closed_preview(&mut self, cx: &mut Context<'_, Self>) {
        if self.preview.as_ref().is_some_and(|preview| preview.closing) {
            self.dismiss_preview(cx);
        }
    }

    pub(super) fn dismiss_outside(&mut self, cx: &mut Context<'_, Self>) {
        let Some(preview) = &mut self.preview else {
            return;
        };
        if std::mem::take(&mut preview.keep_open) || self.choosing_file {
            return;
        }
        self.close_preview(cx);
    }

    pub(super) fn dismiss_preview(&mut self, cx: &mut Context<'_, Self>) {
        if self.preview.take().is_some() {
            self.preview_scheduler.cancel_pending();
            self.project_images.suspend(cx);
            cx.notify();
        }
    }
}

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
