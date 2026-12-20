// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded groups of project labels shared by the drawer and the full page.

use crate::i18n::tr;
use axlauncher_ui::kit::base::{MotionReveal, Spring, spring};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DesignIcon, Div, ElementId, FontWeight, Sizable, Window,
    div, h_flex, library, v_flex,
};
use std::time::Duration;

pub(super) fn wrap() -> Div {
    h_flex().w_full().flex_wrap().gap_1p5()
}

pub(super) fn chip(label: String, mark: Option<AnyElement>, cx: &App) -> Div {
    h_flex()
        .gap_1p5()
        .px_2()
        .h_6()
        .rounded_full()
        .max_w_full()
        .border_1()
        .border_color(cx.theme().input)
        .bg(cx.theme().background)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .children(mark)
        .child(div().min_w_0().truncate().child(label))
}

// The collapsed and animated expanded layouts share one state transition.
#[allow(
    clippy::too_many_lines,
    reason = "The collapsed and animated expanded layouts share one state transition"
)]
pub(super) fn compact_group(
    project: ElementId,
    id: &'static str,
    heading: Div,
    labels: Vec<String>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    const VISIBLE: usize = 6;
    const COLLAPSED_LABELS: usize = VISIBLE - 1;
    let hidden = labels.len().saturating_sub(COLLAPSED_LABELS);
    let mut heading = heading;
    if hidden > 0 {
        let state = window.use_keyed_state((project.clone(), id), cx, |_, _| false);
        let open = *state.read(cx);
        let openness = spring(
            (project.clone(), format!("{id}-openness")),
            f32::from(open),
            Spring::new(Duration::from_millis(220)),
            window,
            cx,
        );
        let (label, icon) = if open {
            (
                tr(cx, "discover.profile.collapse").to_owned(),
                DesignIcon::ChevronUp,
            )
        } else {
            (
                tr(cx, "discover.profile.expand").to_owned(),
                DesignIcon::ChevronDown,
            )
        };
        let button = library::button(id, library::Tone::Subtle, cx)
            .small()
            .label(label)
            .icon(icon)
            .toggled(open)
            .debug_selector(move || id.into())
            .on_click(move |_, _, cx| state.update(cx, toggle));
        heading = heading.child(button);

        let base = wrap()
            .children(
                labels
                    .iter()
                    .take(COLLAPSED_LABELS)
                    .cloned()
                    .map(|name| chip(name, None, cx)),
            )
            .child(more_chip(id, hidden, 1. - openness, cx));
        let expanded = wrap().children(
            labels
                .into_iter()
                .skip(COLLAPSED_LABELS)
                .map(|name| chip(name, None, cx)),
        );
        let tail = v_flex()
            .w_full()
            .child(MotionReveal::new(
                (project, format!("{id}-expanded")),
                openness,
                expanded.opacity(openness).into_any_element(),
            ))
            .debug_selector(move || format!("{id}-tail"));
        return v_flex().gap_1p5().child(heading).child(base).child(tail);
    }

    v_flex()
        .gap_1p5()
        .child(heading)
        .child(wrap().children(labels.into_iter().map(|name| chip(name, None, cx))))
}

fn more_chip(id: &'static str, count: usize, opacity: f32, cx: &App) -> impl IntoElement {
    chip(format!("+{count}"), None, cx)
        .opacity(opacity)
        .id(format!("{id}-more"))
        .debug_selector(move || format!("{id}-more-{count}"))
}

fn toggle(open: &mut bool, cx: &mut Context<'_, bool>) {
    *open = !*open;
    cx.notify();
}
