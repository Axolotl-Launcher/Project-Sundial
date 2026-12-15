// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Page layout surrounding the upgrade steps.
use super::{
    Phase, UpgradeEditor,
    overview::{notice, target_label},
};
use crate::i18n::tr;
use axlauncher_core::desktop::installation::InstanceUpgradeProgress;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Button, Context, DesignIcon, DismissEvent, Div, FontWeight, Icon,
    IntoElement, ProgressState, Render, ScrollableElement, Sizable, Window, div, h_flex,
    library::{self, Tone, button},
    motion, primary_button, px, quiet_progress, v_flex, workflow,
};

impl Phase {
    fn step(&self) -> usize {
        match self {
            Self::Choose(_) => 0,
            Self::Planning(_) | Self::Review { confirm: false, .. } => 1,
            Self::Review { confirm: true, .. } => 2,
            Self::Applying { .. } => 3,
            Self::Complete { .. } => 4,
        }
    }
}

impl Render for UpgradeEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let step = self.phase.step();
        let transition = if matches!(self.phase, Phase::Planning(_)) {
            1
        } else {
            step * 2
        };
        let body = self.body(cx);
        let footer = self.footer(cx);
        workflow::page()
            .id("upgrade-editor")
            .track_focus(&self.focus)
            .debug_selector(|| "upgrade-editor".into())
            .on_key_down(
                cx.listener(|_, event: &axlauncher_ui::KeyDownEvent, _, cx| {
                    Self::escape(event, cx)
                }),
            )
            .child(workflow::header(
                &self.original,
                tr(cx, "upgrade.title"),
                DesignIcon::CircleArrowUp,
                cx,
            ))
            .child(workflow::steps(
                step,
                [
                    "upgrade.versions",
                    "upgrade.compatibility",
                    "upgrade.confirm",
                ]
                .map(|key| tr(cx, key)),
                cx,
            ))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(motion::slide_pane(body, "upgrade-step", transition)),
            )
            .child(footer)
    }
}

impl UpgradeEditor {
    fn escape(event: &axlauncher_ui::KeyDownEvent, cx: &mut Context<'_, Self>) {
        if event.keystroke.key == "escape" {
            cx.stop_propagation();
            cx.emit(DismissEvent);
        }
    }

    fn body(&self, cx: &mut Context<'_, Self>) -> Div {
        let body = v_flex().size_full().min_h_0().gap_3();
        match &self.phase {
            Phase::Choose(error) => body.child(self.choose(error.as_deref(), cx)),
            Phase::Planning(target) => body
                .child(self.versions(target, cx))
                .child(waiting(tr(cx, "instances.upgrade.planning"), cx)),
            Phase::Review {
                review,
                target,
                confirm: false,
            } => body
                .child(self.versions(target, cx))
                .children(
                    review
                        .read(cx)
                        .plan()
                        .catalog_incomplete()
                        .then(|| self.incomplete(cx)),
                )
                .child(review.clone()),
            Phase::Review {
                review,
                target,
                confirm: true,
            } => body.child(self.destination(&review.read(cx).plan(), target, cx)),
            Phase::Applying { stage, target } => body
                .child(self.versions(target, cx))
                .child(progress(*stage, cx)),
            Phase::Complete { target, .. } => body
                .child(self.versions(target, cx))
                .child(self.success(cx)),
        }
    }

    fn incomplete(&self, cx: &Context<'_, Self>) -> Div {
        let retry = button("retry-upgrade-preview", Tone::Normal, cx)
            .small()
            .label(tr(cx, "instances.upgrade.retry-preview"))
            .icon(DesignIcon::RefreshCw)
            .on_click(cx.listener(|view, _, window, cx| view.preview(window, cx)));
        h_flex()
            .gap_2()
            .flex_shrink_0()
            .child(
                notice(
                    tr(cx, "instances.upgrade.preview-partial").into(),
                    false,
                    cx,
                )
                .flex_1(),
            )
            .child(retry)
    }

    fn choose(&self, error: Option<&str>, cx: &App) -> impl IntoElement + use<> {
        let current = h_flex()
            .gap_2()
            .px_3()
            .py_3()
            .bg(library::surface(cx))
            .rounded(px(14.))
            .flex_shrink_0()
            .text_sm()
            .child(
                Icon::new(DesignIcon::Box)
                    .size(px(16.))
                    .text_color(cx.theme().muted_foreground),
            )
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(cx, "upgrade.current")),
            )
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(target_label(&self.current, cx)),
            );
        let invalid =
            self.form.read(cx).game_selection(cx).is_some() && self.selected_game(cx).is_none();
        v_flex()
            .id("upgrade-choose")
            .size_full()
            .gap_3()
            .overflow_y_scrollbar()
            .child(current)
            .child(self.form.clone())
            .children(error.map(|message| notice(message.to_owned(), true, cx)))
            .when(invalid && error.is_none(), |v| {
                v.child(
                    div()
                        .text_sm()
                        .px_1()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr(cx, "upgrade.choose-different")),
                )
            })
    }

    fn footer(&self, cx: &Context<'_, Self>) -> Div {
        let row = workflow::footer(cx);
        if matches!(self.phase, Phase::Applying { .. }) {
            return div();
        }
        if let Phase::Complete { path, .. } = &self.phase {
            let path = path.clone();
            return row
                .justify_end()
                .child(
                    button("upgrade-show", Tone::Normal, cx)
                        .label(tr(cx, "content-index.reveal"))
                        .icon(DesignIcon::FolderOpen)
                        .on_click(move |_, _, cx| cx.reveal_path(&path)),
                )
                .child(workflow::dismiss(tr(cx, "upgrade.done"), true, cx));
        }
        let row = row
            .child(workflow::dismiss(
                tr(cx, "instances.upgrade.cancel"),
                false,
                cx,
            ))
            .child(div().flex_1());
        match &self.phase {
            Phase::Choose(_) => row.child(self.check_button(cx)),
            Phase::Review { confirm, .. } => row
                .child(
                    button("upgrade-back", Tone::Plain, cx)
                        .debug_selector(|| "upgrade-back".into())
                        .icon(DesignIcon::ChevronLeft)
                        .label(tr(cx, "upgrade.back"))
                        .on_click(cx.listener(|view, _, window, cx| view.back(window, cx))),
                )
                .child(self.advance_button(*confirm, cx)),
            _ => row,
        }
    }

    fn check_button(&self, cx: &Context<'_, Self>) -> Button {
        primary_button("upgrade-check", self.selected_game(cx).is_none(), cx)
            .debug_selector(|| "upgrade-check".into())
            .icon(DesignIcon::ScanSearch)
            .label(tr(cx, "instances.upgrade.preview"))
            .on_click(cx.listener(|view, _, window, cx| view.preview(window, cx)))
    }

    fn advance_button(&self, confirm: bool, cx: &Context<'_, Self>) -> Button {
        if !confirm {
            return primary_button("upgrade-next", false, cx)
                .icon(DesignIcon::ArrowRight)
                .debug_selector(|| "upgrade-next".into())
                .label(tr(cx, "upgrade.next"))
                .on_click(cx.listener(|view, _, window, cx| view.next(window, cx)));
        }
        let key = if self.in_place {
            "instances.upgrade.in-place"
        } else {
            "instances.upgrade.create-copy"
        };
        primary_button("upgrade-apply", self.output_name(cx).is_none(), cx)
            .debug_selector(|| "upgrade-apply".into())
            .label(tr(cx, key))
            .icon(DesignIcon::CircleArrowUp)
            .on_click(cx.listener(|view, _, window, cx| view.apply(window, cx)))
    }
}

fn waiting(label: &'static str, cx: &App) -> Div {
    v_flex()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_4()
        .child(
            Icon::new(DesignIcon::ScanSearch)
                .size(px(36.))
                .text_color(cx.theme().muted_foreground),
        )
        .child(label)
        .child(div().w(px(260.)).child(quiet_progress(
            "upgrade-planning",
            label,
            ProgressState::Indeterminate,
            cx,
        )))
}

fn progress(stage: InstanceUpgradeProgress, cx: &App) -> impl IntoElement + use<> {
    use InstanceUpgradeProgress::*;
    let phases = [Copying, PreparingMods, InstallingGame, Publishing];
    let active = phases.iter().position(|s| *s == stage).unwrap_or_default();
    let mut steps = v_flex().gap_3().w_full().max_w(px(420.));
    for (index, item) in phases.into_iter().enumerate() {
        steps = steps.child(progress_row(index, active, tr(cx, progress_key(item)), cx));
    }
    v_flex()
        .id("upgrade-running")
        .flex_1()
        .min_h_0()
        .overflow_y_scrollbar()
        .items_center()
        .child(steps.child(quiet_progress(
            "upgrade-progress",
            tr(cx, progress_key(stage)),
            ProgressState::Indeterminate,
            cx,
        )))
}

fn progress_row(index: usize, active: usize, label: &'static str, cx: &App) -> Div {
    let (icon, color) = match index.cmp(&active) {
        std::cmp::Ordering::Less => (DesignIcon::CircleCheck, cx.theme().success),
        std::cmp::Ordering::Equal => (DesignIcon::CircleArrowRight, cx.theme().foreground),
        std::cmp::Ordering::Greater => (DesignIcon::Circle, cx.theme().muted_foreground),
    };
    h_flex()
        .gap_3()
        .text_sm()
        .text_color(color)
        .child(Icon::new(icon).size(px(17.)))
        .child(label)
}

fn progress_key(stage: InstanceUpgradeProgress) -> &'static str {
    match stage {
        InstanceUpgradeProgress::Copying => "instances.upgrade.copying",
        InstanceUpgradeProgress::PreparingMods => "instances.upgrade.preparing-mods",
        InstanceUpgradeProgress::InstallingGame => "instances.upgrade.installing",
        InstanceUpgradeProgress::Publishing => "instances.upgrade.publishing",
    }
}
