// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded groups of project labels shared by the drawer and the full page.

use crate::i18n::tr;
use axlauncher_ui::kit::base::{MotionReveal, Spring, spring};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, Context, DesignIcon, Div, ElementId, Entity, FontWeight,
    Sizable, Window, div, h_flex, library, v_flex,
};
use std::time::Duration;

/// Animation duration for expanding profile chips.
const CHIP_EXPANSION_SPRING: std::time::Duration = Duration::from_millis(220);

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
    const COLLAPSED_LABELS: usize = 5;
    let hidden = labels.len().saturating_sub(COLLAPSED_LABELS);
    if hidden == 0 {
        return v_flex()
            .gap_1p5()
            .child(heading)
            .child(wrap().children(labels.into_iter().map(|name| chip(name, None, cx))));
    }

    let state = window.use_keyed_state((project.clone(), id), cx, |_, _| false);
    let open = *state.read(cx);
    let openness = spring(
        (project.clone(), format!("{id}-openness")),
        f32::from(open),
        Spring::new(CHIP_EXPANSION_SPRING),
        window,
        cx,
    );
    let heading = heading.child(expansion_button(id, state, open, cx));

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
    v_flex().gap_1p5().child(heading).child(base).child(tail)
}

fn expansion_button(id: &'static str, state: Entity<bool>, open: bool, cx: &App) -> Button {
    let (key, icon) = if open {
        ("discover.profile.collapse", DesignIcon::ChevronUp)
    } else {
        ("discover.profile.expand", DesignIcon::ChevronDown)
    };
    library::button(id, library::Tone::Subtle, cx)
        .small()
        .label(tr(cx, key))
        .icon(icon)
        .toggled(open)
        .debug_selector(move || id.into())
        .on_click(move |_, _, cx| state.update(cx, toggle))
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

/// Collapse consecutive patch releases only. A gap always starts another chip.
pub(super) fn game_ranges(games: &[String]) -> Vec<String> {
    let mut result = Vec::new();
    let mut versions = games.iter().map(String::as_str).peekable();
    while let Some(newest) = versions.next() {
        let mut oldest = newest;
        while let Some(previous) = versions.next_if(|candidate| adjacent(oldest, candidate)) {
            oldest = previous;
        }
        result.push(if oldest == newest {
            newest.into()
        } else {
            format!("{oldest}–{newest}")
        });
    }
    result
}

fn adjacent(newer: &str, older: &str) -> bool {
    let Some((series, patch)) = newer.rsplit_once('.') else {
        return false;
    };
    if !series.contains('.') || !series.split('.').all(|part| part.parse::<u32>().is_ok()) {
        return false;
    }
    let previous = older
        .strip_prefix(series)
        .and_then(|s| s.strip_prefix('.'))
        .unwrap_or("");
    let previous = if older == series {
        Some(0)
    } else {
        previous.parse::<u32>().ok()
    };
    matches!((patch.parse::<u32>(), previous), (Ok(a), Some(b)) if b.checked_add(1) == Some(a))
}
