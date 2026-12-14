// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Search results as continuous list rows, and the action every result
//! keeps visible: download without an instance, install with one.

use axlauncher_content_render::ContentImages;
use axlauncher_core::desktop::content_catalog::ProjectSummary;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, Context, DesignIcon, Disableable, ElementId, IconName,
    IntoElement, ListRowKind, MouseButton, TagKind, Window, card_action, card_action_shape,
    card_stat, div, h_flex, list_description, list_primary, list_row, list_title, motion,
    secondary_button, tag, v_flex,
};

use super::super::instance::InstanceAction;
use super::super::presentation::{LIST_ROW_HEIGHT, ResultLayout};
use super::super::preview::PreviewOrigin;
use super::super::project_icon::project_icon;
use super::super::toolbar::PAGE_INSET;
use super::super::{
    Discover,
    project_labels::{category_labels, compact_count, primary_name},
    provider_label,
};
use crate::i18n::tr;

/// The rounding of the list block that holds the rows.
const LIST_RADIUS: axlauncher_ui::Pixels = axlauncher_ui::px(14.);
/// Width of the aligned download and follower columns.
const STATS_WIDTH: axlauncher_ui::Pixels = axlauncher_ui::px(200.);
/// Width of one statistic inside the statistics columns.
const STAT_WIDTH: axlauncher_ui::Pixels = axlauncher_ui::px(100.);
/// Width of the category column, so tags align across rows.
const CATEGORY_WIDTH: axlauncher_ui::Pixels = axlauncher_ui::px(140.);

/// How a result is drawn, which decides the action's emphasis.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Surface {
    Row,
    Card,
}

impl Discover {
    pub(super) fn render_results(
        &self,
        projects: &[ProjectSummary],
        images: &ContentImages,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        if projects.is_empty() {
            return div().into_any_element();
        }
        let layout = self.presentation.layout();
        let body = match layout {
            ResultLayout::Grid => self.render_grid(projects, images, window, cx),
            ResultLayout::List => self.render_list(projects, images, window, cx),
        };
        let key = match layout {
            ResultLayout::Grid => "discover-results-grid",
            ResultLayout::List => "discover-results-list",
        };
        motion::fade_in(div().w_full().child(body), key).into_any_element()
    }

    fn render_list(
        &self,
        projects: &[ProjectSummary],
        images: &ContentImages,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let rows: Vec<_> = projects
            .iter()
            .enumerate()
            .map(|(index, project)| self.render_row(index, project, images, window, cx))
            .collect();
        div()
            .px(PAGE_INSET)
            .child(
                v_flex()
                    .w_full()
                    .overflow_hidden()
                    .rounded(LIST_RADIUS)
                    .children(rows),
            )
            .into_any_element()
    }

    fn render_row(
        &self,
        index: usize,
        project: &ProjectSummary,
        images: &ContentImages,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let kind = ListRowKind::Resource;
        let name = primary_name(project, cx).to_owned();
        let picked = matches!(
            self.instance_action(project),
            Some(InstanceAction::Available { selected: true })
        );
        let title = h_flex()
            .min_w_0()
            .gap_2p5()
            .child(list_title(kind, name.clone(), false, cx))
            .children(project.author.clone().map(|author| {
                div()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(author)
            }))
            .children(picked.then(|| {
                tag(
                    ("catalog-project-picked", index),
                    TagKind::Primary,
                    tr(cx, "discover.picked"),
                    cx,
                )
            }));
        let origin = PreviewOrigin::of(project, name);
        list_row(
            result_id("catalog-project-row", project),
            kind,
            index,
            self.is_previewed(project),
            cx,
        )
        .min_h(LIST_ROW_HEIGHT)
        .h(LIST_ROW_HEIGHT)
        .py_0()
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, cx.listener(Self::keep_preview))
        .on_click(cx.listener(move |view, _, window, cx| {
            view.open_preview(origin.clone(), window, cx);
        }))
        .child(project_icon(
            project.icon_url.as_deref(),
            images,
            window,
            cx,
        ))
        .child(
            list_primary(kind, title).when(!project.summary.is_empty(), |primary| {
                primary.child(list_description(project.summary.clone(), cx))
            }),
        )
        .child(row_category(index, project, cx))
        .child(row_stats(project, cx))
        .child(self.result_action(project, Surface::Row, cx))
        .into_any_element()
    }

    /// Marks a press on a result so the drawer's outside-click dismissal
    /// leaves the preview for that result to replace.
    pub(super) fn keep_preview(
        &mut self,
        _: &axlauncher_ui::MouseDownEvent,
        _: &mut Window,
        _: &mut Context<'_, Self>,
    ) {
        if let Some(preview) = &mut self.preview {
            preview.keep_open = true;
        }
    }

    pub(super) fn is_previewed(&self, project: &ProjectSummary) -> bool {
        self.preview
            .as_ref()
            .is_some_and(|preview| !preview.closing && preview.origin.is(project))
    }

    /// The action a result keeps visible. It consumes the click so the
    /// preview stays closed.
    pub(super) fn result_action(
        &self,
        project: &ProjectSummary,
        surface: Surface,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        if let Some(pack) = self.project_modpack_button(project, cx) {
            return shape(pack, surface).into_any_element();
        }
        let id = result_id("catalog-project-action", project);
        let button = match self.instance_action(project) {
            Some(InstanceAction::Checking) => action(id, false, surface, cx)
                .label(tr(cx, "content-cart.checking-installed"))
                .disabled(true),
            Some(InstanceAction::Retry) => action(id, false, surface, cx)
                .icon(IconName::Redo)
                .label(tr(cx, "content-cart.retry-installed"))
                .on_click(cx.listener(Self::retry_from_result)),
            Some(InstanceAction::Installed) => action(id, false, surface, cx)
                .icon(IconName::Check)
                .label(tr(cx, "content-cart.installed"))
                .disabled(true),
            Some(InstanceAction::Available { selected }) => {
                Self::selection_action(id, project, selected, surface, cx)
            }
            None => Self::download_action(id, project, surface, cx),
        };
        button.into_any_element()
    }

    /// Installing adds the project to the pending list; a selected project
    /// offers the same control to take it back out.
    fn selection_action(
        id: ElementId,
        project: &ProjectSummary,
        selected: bool,
        surface: Surface,
        cx: &Context<'_, Self>,
    ) -> Button {
        let (icon, label) = if selected {
            (IconName::Check, "discover.picked")
        } else {
            (IconName::Plus, "content-cart.install")
        };
        let project = project.clone();
        action(id, !selected, surface, cx)
            .icon(icon)
            .label(tr(cx, label))
            .when(selected, |button| {
                button.accessibility_label(tr(cx, "discover.unpick"))
            })
            .on_click(cx.listener(move |view, _, _, cx| view.toggle_from_result(&project, cx)))
    }

    /// Without an instance, the action opens the download choices.
    fn download_action(
        id: ElementId,
        project: &ProjectSummary,
        surface: Surface,
        cx: &Context<'_, Self>,
    ) -> Button {
        let project = project.clone();
        action(id, surface == Surface::Card, surface, cx)
            .icon(DesignIcon::Download)
            .label(tr(cx, "discover.download"))
            .on_click(cx.listener(move |view, _, window, cx| {
                view.download_from_result(&project, window, cx);
            }))
    }

    // Result actions consume the click so the preview behind them stays closed.
    fn retry_from_result(
        &mut self,
        _: &axlauncher_ui::ClickEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        cx.stop_propagation();
        self.retry_installation_check(cx);
    }

    fn toggle_from_result(&mut self, project: &ProjectSummary, cx: &mut Context<'_, Self>) {
        cx.stop_propagation();
        self.toggle_selection(project, cx);
    }

    fn download_from_result(
        &mut self,
        project: &ProjectSummary,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        cx.stop_propagation();
        self.open_download_dialog(project, window, cx);
    }
}

fn action(id: ElementId, emphasized: bool, surface: Surface, cx: &App) -> Button {
    match surface {
        Surface::Card => card_action(id, emphasized, cx),
        Surface::Row if emphasized => axlauncher_ui::primary_button(id, false, cx).flex_shrink_0(),
        Surface::Row => secondary_button(id, false, cx).flex_shrink_0(),
    }
}

/// Gives a modpack's own install action the result's shape.
fn shape(button: Button, surface: Surface) -> Button {
    match surface {
        Surface::Card => card_action_shape(button),
        Surface::Row => button,
    }
}

/// The leading category in a fixed-width column, so tags align across rows.
fn row_category(index: usize, project: &ProjectSummary, cx: &App) -> impl IntoElement + use<> {
    let label = category_labels(&project.categories, cx).into_iter().next();
    div()
        .w(CATEGORY_WIDTH)
        .flex_shrink_0()
        .children(label.map(|label| {
            tag(
                ("catalog-project-category", index),
                TagKind::Neutral,
                label,
                cx,
            )
        }))
}

/// Downloads and followers in aligned columns; a missing count is left blank.
fn row_stats(project: &ProjectSummary, cx: &App) -> impl IntoElement + use<> {
    let stat = |icon: DesignIcon, count: Option<u64>| {
        div()
            .w(STAT_WIDTH)
            .children(count.map(|count| card_stat(icon, compact_count(count), cx)))
    };
    h_flex()
        .w(STATS_WIDTH)
        .flex_shrink_0()
        .child(stat(DesignIcon::Download, project.downloads))
        .child(stat(DesignIcon::Heart, project.follows))
}

pub(super) fn result_id(namespace: &str, project: &ProjectSummary) -> ElementId {
    ElementId::Name(
        format!(
            "{namespace}:{}:{}",
            provider_label(project.source),
            project.id
        )
        .into(),
    )
}
