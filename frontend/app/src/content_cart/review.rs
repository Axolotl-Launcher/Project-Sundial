// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

use axlauncher_content_render::ContentImages;

use axlauncher_core::desktop::content::{
    ContentError, ContentInstallReport, ContentInstance, ContentOperation, ContentOutput,
    ContentPlan, DesktopContent, OperationError, PlanNoteKind, ProjectRef, ResourceKind,
};
use axlauncher_scheduler::{FrontendScheduler, UiKey};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, AsyncApp, Context, EventEmitter, IntoElement, Label, Window,
};

use crate::{
    project_content::operation_error_key,
    ui_scheduler::{submit_latest_window_reply, submit_window_reply},
};

use super::{Analysis, CartEntry, destination};

const REVIEW_KEY: UiKey = "content-cart.review";
const INSTALL_KEY: UiKey = "content-cart.install";
const ADMISSION_KEY: UiKey = "content-cart.install-admission";
#[path = "sources.rs"]
mod sources;
#[path = "summary.rs"]
mod summary;
#[path = "unresolved.rs"]
mod unresolved;
#[path = "view.rs"]
mod view;
#[path = "world.rs"]
mod world;
pub(crate) use unresolved::unresolved_key;
use view::optional_pages;

type InstallFinished = Rc<dyn Fn(Result<&ContentInstallReport, OperationError>, &mut App)>;

/// The instance the review installs into, as the target card shows it.
pub(crate) struct ReviewTarget {
    pub(crate) name: String,
    pub(crate) detail: String,
}

pub(crate) struct ReviewRequest {
    pub(crate) service: DesktopContent,
    pub(crate) instance: ContentInstance,
    pub(crate) kind: ResourceKind,
    pub(crate) roots: Vec<ProjectRef>,
    pub(crate) analysis: Option<Analysis>,
    pub(crate) target: ReviewTarget,
    /// Names and icons the pending list already knows, shown before the plan resolves.
    pub(crate) labels: BTreeMap<ProjectRef, CartEntry>,
    pub(crate) images: ContentImages,
}

/// What the review asks of the page that shows it.
pub(crate) enum ReviewEvent {
    /// Leaves the review for browsing; the pending list stays as it is.
    Close,
    /// Take this project out of the pending list.
    Remove(ProjectRef),
}

impl EventEmitter<ReviewEvent> for Review {}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Loading,
    ChooseWorld,
    Ready,
    Failed(&'static str),
    Installing,
    Admitted,
}

pub(crate) struct Review {
    request: ReviewRequest,
    ui: FrontendScheduler,
    finished: InstallFinished,
    plan: Option<ContentPlan>,
    state: State,
    accepted: BTreeSet<ProjectRef>,
    expanded: BTreeSet<String>,
    alpha_confirmed: bool,
    optional_page: usize,
    worlds: Option<world::WorldPicker>,
    world: Option<String>,
}

impl Review {
    pub(crate) fn new(
        request: ReviewRequest,
        ui: FrontendScheduler,
        finished: InstallFinished,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let mut view = Self {
            request,
            ui,
            finished,
            plan: None,
            state: State::Loading,
            accepted: BTreeSet::new(),
            expanded: BTreeSet::new(),
            alpha_confirmed: false,
            optional_page: 1,
            worlds: None,
            world: None,
        };
        match view.request.analysis.take() {
            Some(Analysis::Plan(reply)) => view.await_plan(reply, window, cx),
            Some(Analysis::Worlds(reply)) => view.await_worlds(reply, window, cx),
            None => view.reload(window, cx),
        }
        view
    }

    /// Reviews a changed selection, such as after a project was removed here.
    pub(crate) fn set_roots(
        &mut self,
        roots: Vec<ProjectRef>,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.state == State::Installing {
            return;
        }
        self.request.roots = roots;
        self.reload(window, cx);
    }

    /// Whether the plan was handed to the installer, so leaving must wait.
    pub(crate) fn is_installing(&self) -> bool {
        self.state == State::Installing
    }

    fn reload(&mut self, window: &Window, cx: &mut Context<'_, Self>) {
        if self.request.kind == ResourceKind::DataPack && self.world.is_none() {
            self.load_worlds(window, cx);
        } else {
            self.load(window, cx);
        }
    }

    fn load(&mut self, window: &Window, cx: &mut Context<'_, Self>) {
        let Some(destination) = destination(self.request.kind, self.world.as_deref()) else {
            return;
        };
        let service = self.request.service.clone();
        let instance = self.request.instance.clone();
        let roots = self.request.roots.clone();
        let accepted = self.accepted.iter().cloned().collect();
        self.await_plan(
            async move { service.plan(&instance, destination, roots, accepted).await },
            window,
            cx,
        );
    }

    fn await_plan(
        &mut self,
        reply: impl Future<Output = Result<ContentPlan, ContentError>> + 'static,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.alpha_confirmed = false;
        self.expanded.clear();
        self.state = State::Loading;
        submit_latest_window_reply(
            &self.ui,
            REVIEW_KEY,
            reply,
            |view, result, _, _| match result {
                Ok(plan) => {
                    view.optional_page = view.optional_page.min(optional_pages(&plan).max(1));
                    view.plan = Some(plan);
                    view.state = State::Ready;
                }
                Err(error) => {
                    tracing::debug!(%error, "content review query failed");
                    view.state = State::Failed("content-cart.review-failed");
                }
            },
            window,
            cx,
        );
        cx.notify();
    }

    fn change_optional(
        &mut self,
        project: ProjectRef,
        checked: bool,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        if checked {
            self.accepted.insert(project);
        } else {
            self.accepted.remove(&project);
        }
        self.load(window, cx);
    }

    fn install(&mut self, window: &Window, cx: &mut Context<'_, Self>) {
        let Some(plan) = self.ready_plan().cloned() else {
            return;
        };
        let (operation, admission) = match self.request.service.install(plan) {
            Ok(operation) => operation,
            Err(error) => {
                self.state = State::Failed(operation_error_key(error));
                cx.notify();
                return;
            }
        };
        self.state = State::Installing;
        submit_window_reply(
            &self.ui,
            ADMISSION_KEY,
            admission,
            Self::close_after_admission,
            window,
            cx,
        );
        let receipt = self.finished.clone();
        let app = cx.to_async();
        submit_window_reply(
            &self.ui,
            INSTALL_KEY,
            install_with_receipt(operation, app, receipt),
            Self::show_install_error,
            window,
            cx,
        );
        cx.notify();
    }

    /// Leaves for browsing once the task is admitted; Downloads tracks the rest.
    fn close_after_admission(
        &mut self,
        admitted: Result<(), futures::channel::oneshot::Canceled>,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if admitted.is_ok() {
            self.state = State::Admitted;
            cx.emit(ReviewEvent::Close);
        }
    }

    fn show_install_error(
        &mut self,
        result: Result<ContentOutput<ContentInstallReport>, OperationError>,
        _: &mut Window,
        _: &mut Context<'_, Self>,
    ) {
        if let Err(error) = result {
            self.state = State::Failed(operation_error_key(error));
        }
    }

    fn has_alpha(&self) -> bool {
        self.plan.as_ref().is_some_and(|plan| {
            plan.notes()
                .iter()
                .any(|note| note.kind == PlanNoteKind::Alpha)
        })
    }

    fn ready_plan(&self) -> Option<&ContentPlan> {
        let plan = self.plan.as_ref()?;
        (self.state == State::Ready
            && plan.unresolved().is_empty()
            && (!self.has_alpha() || self.alpha_confirmed))
            .then_some(plan)
    }
}

fn display_name<'a>(plan: &'a ContentPlan, project: &'a ProjectRef) -> &'a str {
    plan.project_name(project).unwrap_or(project.as_str())
}

/// The dependency's initial in its well; the plan carries no icon for it.
fn initial_icon(name: &str, cx: &App) -> impl IntoElement + use<> {
    let initial = name.chars().next().map(|c| c.to_uppercase().to_string());
    Label::new(initial.unwrap_or_default())
        .text_lg()
        .text_color(cx.theme().muted_foreground)
}

/// A selected project's icon from the pending list, or a package glyph.
fn row_icon(
    entry: Option<&CartEntry>,
    images: &ContentImages,
    window: &mut Window,
    cx: &mut App,
) -> axlauncher_ui::AnyElement {
    use axlauncher_ui::{DesignIcon, Icon, ObjectFit, Styled, img};
    let image = entry
        .and_then(|entry| entry.icon_url.as_deref())
        .and_then(|url| images.load(url, window, cx));
    match image {
        Some(image) => img(image)
            .size_full()
            .object_fit(ObjectFit::Contain)
            .into_any_element(),
        None => Icon::new(DesignIcon::Package)
            .size_5()
            .text_color(cx.theme().muted_foreground)
            .into_any_element(),
    }
}

async fn install_with_receipt(
    operation: ContentOperation<ContentInstallReport>,
    app: AsyncApp,
    receipt: InstallFinished,
) -> Result<ContentOutput<ContentInstallReport>, OperationError> {
    let result = operation.result().await;
    app.update(|cx| {
        receipt(
            result
                .as_ref()
                .map(|output| &output.report)
                .map_err(|&error| error),
            cx,
        )
    });
    result
}

#[cfg(test)]
#[path = "../../../../tests/frontend/app/src/content_cart/review.rs"]
mod tests;
