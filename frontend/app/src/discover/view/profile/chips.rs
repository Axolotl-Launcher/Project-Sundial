// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded groups of project labels shared by the drawer and the full page.

use crate::i18n::{interpolate, tr};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DesignIcon, Div, ElementId, FontWeight, Sizable, Window,
    div, h_flex, library, v_flex,
};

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

pub(super) fn compact_group(
    project: ElementId,
    id: &'static str,
    heading: Div,
    labels: Vec<String>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    const VISIBLE: usize = 6;
    let hidden = labels.len().saturating_sub(VISIBLE);
    let mut heading = heading;
    let mut limit = VISIBLE;
    if hidden > 0 {
        let state = window.use_keyed_state((project, id), cx, |_, _| false);
        let open = *state.read(cx);
        let (label, icon) = if open {
            limit = labels.len();
            (
                tr(cx, "discover.profile.collapse").to_owned(),
                DesignIcon::ChevronUp,
            )
        } else {
            (
                interpolate(
                    tr(cx, "discover.profile.more"),
                    &[("count", &hidden.to_string())],
                ),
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
    }
    let chips = labels
        .into_iter()
        .take(limit)
        .map(|name| chip(name, None, cx));
    v_flex()
        .gap_1p5()
        .child(heading)
        .child(wrap().children(chips))
}

fn toggle(open: &mut bool, cx: &mut Context<'_, bool>) {
    *open = !*open;
    cx.notify();
}
