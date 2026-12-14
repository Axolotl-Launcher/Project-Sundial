// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The drawer's footer for the context's action, and the instance list that
//! unfolds above it when the player chooses where to install.

use axlauncher_core::desktop::content_catalog::{ProjectKind, ProjectSummary};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, ButtonVariants, ClickEvent, Context, DesignIcon,
    Disableable, ElementId, Icon, IconName, IntoElement, Window, div, drawer_action, drawer_footer,
    h_flex, motion, secondary_button, target_selector, v_flex,
};

use super::super::super::instance::{InstanceAction, InstanceChoice};
use super::super::super::preview::{Preview, PreviewDetails};
use super::super::super::{Discover, DiscoverEvent};
use super::super::muted;
use crate::i18n::tr;

/// How far the instance list drops while it unfolds.
const PICKER_TRAVEL: axlauncher_ui::Pixels = axlauncher_ui::px(8.);
/// Height of the footer actions, matching the primary pill.
const FOOTER_ACTION_HEIGHT: axlauncher_ui::Pixels = axlauncher_ui::px(44.);
/// Height of one instance in the unfolded list.
const CHOICE_HEIGHT: axlauncher_ui::Pixels = axlauncher_ui::px(48.);
/// The unfolded list scrolls past this height so the footer stays in view.
const PICKER_MAX_HEIGHT: axlauncher_ui::Pixels = axlauncher_ui::px(260.);
/// Loader kinds that cannot run mods.
const VANILLA: &str = "vanilla";

impl Discover {
    pub(super) fn drawer_bottom(
        &self,
        preview: &Preview,
        project: Option<&ProjectSummary>,
        cx: &Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let footer = drawer_footer(cx);
        let Some(project) = project else {
            return footer.child(div().flex_1());
        };
        if let Some(pack) = self.project_modpack_button(project, cx) {
            return footer
                .child(div().flex_1())
                .child(axlauncher_ui::card_action_shape(pack));
        }
        match self.instance_action(project) {
            Some(action) => footer
                .child(div().flex_1())
                .child(self.drawer_instance_action(project, action, cx)),
            None => footer
                .child(self.drawer_target_button(preview, cx))
                .child(self.drawer_download(preview, cx)),
        }
    }

    /// The bound instance's action: selection, or the installation state.
    fn drawer_instance_action(
        &self,
        project: &ProjectSummary,
        action: InstanceAction,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let primary = |label: &'static str, disabled: bool| {
            drawer_action("discover-drawer-install", disabled, cx).label(tr(cx, label))
        };
        match action {
            InstanceAction::Checking => primary("content-cart.checking-installed", true),
            InstanceAction::Installed => {
                primary("content-cart.installed", true).icon(IconName::Check)
            }
            InstanceAction::Retry => primary("content-cart.retry-installed", false)
                .on_click(cx.listener(Self::retry_from_drawer)),
            InstanceAction::Available { selected } => {
                let toggle = project.clone();
                selection_button(selected, cx)
                    .on_click(cx.listener(move |view, _, _, cx| view.toggle_selection(&toggle, cx)))
            }
        }
        .into_any_element()
    }

    /// The instance action on the full page, matching the drawer's footer.
    pub(in crate::discover) fn instance_buttons(
        &self,
        project: &ProjectSummary,
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        let action = self.instance_action(project)?;
        Some(self.drawer_instance_action(project, action, cx))
    }

    fn retry_from_drawer(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        self.retry_installation_check(cx);
    }

    fn toggle_picker(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        if let Some(preview) = &mut self.preview {
            preview.picking = !preview.picking;
            cx.notify();
        }
    }

    fn drawer_target_button(&self, preview: &Preview, cx: &Context<'_, Self>) -> AnyElement {
        target_selector(
            "discover-drawer-target",
            Icon::new(DesignIcon::Boxes).size_5(),
            tr(cx, "discover.target.choose"),
            tr(cx, "discover.target.choose-hint"),
            false,
            cx,
        )
        .flex_1()
        .flex_shrink(1.)
        .min_w_0()
        .max_w_full()
        .toggled(preview.picking)
        .on_click(cx.listener(Self::toggle_picker))
        .into_any_element()
    }

    /// Opens the same download choices as the result action.
    fn drawer_download(&self, preview: &Preview, cx: &Context<'_, Self>) -> AnyElement {
        let project = preview_summary(preview).cloned();
        let button = drawer_action("discover-drawer-download", project.is_none(), cx)
            .icon(DesignIcon::Download)
            .label(tr(cx, "discover.download"));
        let Some(project) = project else {
            return button.into_any_element();
        };
        button
            .on_click(cx.listener(move |view, _, window, cx| {
                view.open_download_dialog(&project, window, cx);
            }))
            .into_any_element()
    }

    /// The instances the previewed project can go to, unfolded above the footer.
    pub(super) fn drawer_picker(
        &self,
        project: Option<&ProjectSummary>,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let kind = project
            .and_then(|project| project.kinds.first().copied())
            .unwrap_or_else(|| self.kind(cx));
        let choices = self.instance_choices();
        let rows: Vec<_> = choices
            .iter()
            .enumerate()
            .map(|(index, choice)| self.picker_choice(index, choice, kind, project, cx))
            .collect();
        let empty = choices.is_empty().then(|| no_instances(cx));
        let list = v_flex()
            .id("discover-drawer-picker")
            .w_full()
            .max_h(PICKER_MAX_HEIGHT)
            .overflow_y_scroll()
            .px_3()
            .py_2()
            .gap_0p5()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .px_2()
                    .pb_1()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(cx, "discover.target.section")),
            )
            .children(rows)
            .children(empty);
        motion::drop_in(list, "discover-drawer-picker", PICKER_TRAVEL).into_any_element()
    }

    /// One instance in the unfolded list; choosing it carries the project there.
    fn picker_choice(
        &self,
        index: usize,
        choice: &InstanceChoice,
        kind: ProjectKind,
        project: Option<&ProjectSummary>,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let unavailable = kind == ProjectKind::Mod && choice.loader_kind == VANILLA;
        let detail = if unavailable {
            tr(cx, "discover.target.needs-loader").to_owned()
        } else {
            format!("{} · {}", choice.version, choice.loader)
        };
        let carried = project.cloned();
        Button::new(ElementId::named_usize(
            "discover-drawer-target-choice",
            index,
        ))
        .ghost()
        .w_full()
        .h(CHOICE_HEIGHT)
        .justify_start()
        .disabled(unavailable)
        .child(choice_label(choice.name.clone(), detail, cx))
        .on_click(cx.listener(move |view, _, window, cx| {
            view.choose_target(index, carried.as_ref(), window, cx);
        }))
        .into_any_element()
    }
}

/// Selected projects take a quiet surface with a way back out; others offer selection.
fn selection_button(selected: bool, cx: &App) -> Button {
    if selected {
        return secondary_button("discover-drawer-select", false, cx)
            .h(FOOTER_ACTION_HEIGHT)
            .icon(IconName::Check)
            .label(tr(cx, "discover.picked"))
            .accessibility_label(tr(cx, "discover.unpick"));
    }
    drawer_action("discover-drawer-select", false, cx)
        .icon(IconName::Plus)
        .label(tr(cx, "discover.pick"))
}

fn choice_label(name: String, detail: String, cx: &App) -> impl IntoElement + use<> {
    let lines = v_flex()
        .min_w_0()
        .items_start()
        .child(
            div()
                .truncate()
                .text_sm()
                .font_weight(axlauncher_ui::FontWeight::SEMIBOLD)
                .child(name),
        )
        .child(
            div()
                .truncate()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(detail),
        );
    h_flex()
        .w_full()
        .gap_3()
        .child(Icon::new(DesignIcon::Box).size_4())
        .child(lines)
}

/// Explains that no instance can take content and offers instance management.
fn no_instances(cx: &Context<'_, Discover>) -> impl IntoElement + use<> {
    v_flex()
        .gap_2()
        .items_start()
        .px_2()
        .child(muted(tr(cx, "discover.target.empty"), cx))
        .child(
            secondary_button("discover-drawer-manage-instances", false, cx)
                .icon(DesignIcon::LibraryBig)
                .label(tr(cx, "discover.target.manage"))
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                    cx.emit(DiscoverEvent::ManageInstances);
                })),
        )
}

fn preview_summary(preview: &Preview) -> Option<&ProjectSummary> {
    match &preview.details {
        PreviewDetails::Ready(details) => Some(&details.project),
        PreviewDetails::Loading | PreviewDetails::Failed(_) => preview.origin.summary.as_ref(),
    }
}
