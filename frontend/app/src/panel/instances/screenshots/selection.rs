// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Selection positions belong to one sorted, filtered snapshot.
use super::{RootView, Screenshots};
use crate::i18n::{interpolate, tr};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Context, DesignIcon, Div, ElementId, div, h_flex,
    library::{Tone, button},
    px,
};
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Selection {
    pub(super) positions: BTreeSet<usize>,
    pub(super) anchor: Option<usize>,
    pub(super) drag: Option<super::marquee::Drag>,
    pub(super) exported: bool,
}

impl Selection {
    pub(super) fn active(&self) -> bool {
        !self.positions.is_empty()
    }

    pub(super) fn contains(&self, position: usize) -> bool {
        self.positions.contains(&position)
    }
}

impl RootView {
    pub(super) fn click_screenshot(
        &mut self,
        position: usize,
        event: &axlauncher_ui::ClickEvent,
        window: &mut axlauncher_ui::Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let axlauncher_ui::ClickEvent::Mouse(click) = event
            && super::marquee::moved(click.down.position, click.up.position)
        {
            return;
        }
        let modifiers = event.modifiers();
        if modifiers.control
            || modifiers.platform
            || modifiers.shift
            || self.screenshots.selection.active()
        {
            self.screenshots.select(position, modifiers.shift);
            cx.notify();
        } else {
            self.view_screenshot(position, window, cx);
        }
    }

    pub(super) fn screenshot_key(
        &mut self,
        event: &axlauncher_ui::KeyDownEvent,
        window: &mut axlauncher_ui::Window,
        cx: &mut Context<'_, Self>,
    ) {
        use axlauncher_ui::Focusable;
        let state = &mut self.screenshots;
        if state.input.read(cx).focus_handle(cx).is_focused(window) {
            return;
        }
        let keys = &event.keystroke;
        match keys.key.as_str() {
            "a" if keys.modifiers.control || keys.modifiers.platform => state.select_all_visible(),
            "escape" if state.selection.active() => state.selection = Selection::default(),
            _ => return super::filters::shortcut(event, &state.input, window, cx),
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl Screenshots {
    fn select_all_visible(&mut self) {
        self.selection.exported = false;
        self.selection.positions = self.timeline.expanded(self.visible.len()).collect();
        self.selection.anchor = self.selection.positions.first().copied();
    }
    pub(super) fn selected(&self) -> Vec<super::Screenshot> {
        self.selection
            .positions
            .iter()
            .filter_map(|i| self.at(*i).cloned())
            .collect()
    }

    pub(super) fn select(&mut self, position: usize, shift: bool) {
        if position >= self.visible.len() {
            return;
        }
        let selection = &mut self.selection;
        selection.exported = false;
        if let Some(anchor) = selection.anchor.filter(|_| shift) {
            let range = anchor.min(position)..=anchor.max(position);
            selection.positions.extend(
                self.timeline
                    .expanded(self.visible.len())
                    .filter(|i| range.contains(i)),
            );
            return;
        }
        if selection.positions.remove(&position) {
            selection.anchor = selection.positions.last().copied();
        } else {
            selection.positions.insert(position);
            selection.anchor = Some(position);
        }
    }

    pub(super) fn toggle_day(&mut self, range: std::ops::Range<usize>) {
        let selection = &mut self.selection;
        selection.exported = false;
        if range.clone().all(|i| selection.contains(i)) {
            selection.positions.retain(|i| !range.contains(i));
            selection.anchor = selection.positions.last().copied();
        } else {
            selection.anchor = Some(range.start);
            selection.positions.extend(range);
        }
    }

    pub(super) fn prune_selection(&mut self) {
        let open: BTreeSet<_> = self.timeline.expanded(self.visible.len()).collect();
        self.selection.positions.retain(|i| open.contains(i));
        self.selection.anchor = self.selection.anchor.filter(|i| open.contains(i));
    }

    pub(super) fn selection_tools(&self, root: &RootView, cx: &Context<'_, RootView>) -> Div {
        let count = self.selection.positions.len().to_string();
        let status = if self.selection.exported {
            div()
                .debug_selector(|| "screenshots.exported".into())
                .child(tr(cx, "screenshots.exported"))
        } else {
            div()
                .debug_selector(|| format!("screenshots-selected-{count}"))
                .child(interpolate(
                    tr(cx, "screenshots.selected"),
                    &[("count", &count)],
                ))
        };
        let all = button("screenshots-all", Tone::Normal, cx)
            .debug_selector(|| "screenshots-all".into())
            .label(tr(cx, "screenshots.select-all"))
            .on_click(cx.listener(|view, _, _, cx| {
                view.screenshots.select_all_visible();
                cx.notify();
            }));
        let clear = button("screenshots-clear", Tone::Plain, cx)
            .debug_selector(|| "screenshots-clear".into())
            .label(tr(cx, "screenshots.clear"))
            .on_click(cx.listener(|view, _, _, cx| {
                view.screenshots.selection = Selection::default();
                cx.notify();
            }));
        h_flex()
            .w_full()
            .flex_shrink_0()
            .gap_2()
            .px_4()
            .py_2()
            .child(status.min_w_0().truncate().text_sm())
            .child(div().flex_1())
            .child(all)
            .child(clear)
            .child(root.membership_menu(cx))
            .child(self.batch_tools(cx))
    }

    pub(super) fn selection_toggle(&self, position: usize, cx: &Context<'_, RootView>) -> Div {
        let chosen = self.selection.contains(position);
        let tone = if chosen { Tone::Strong } else { Tone::Normal };
        let icon = if chosen {
            DesignIcon::Check
        } else {
            DesignIcon::Circle
        };
        let toggle = button(
            ElementId::named_usize("screenshot-toggle", position),
            tone,
            cx,
        )
        .debug_selector(move || format!("screenshot-toggle-{position}"))
        .toggled(chosen)
        .rounded_full()
        .w(px(28.))
        .h(px(28.))
        .icon(icon)
        .accessibility_label(tr(cx, "screenshots.select"))
        .on_click(
            cx.listener(move |view, event: &axlauncher_ui::ClickEvent, _, cx| {
                cx.stop_propagation();
                view.screenshots.select(position, event.modifiers().shift);
                cx.notify();
            }),
        );
        div()
            .absolute()
            .top_2()
            .right_2()
            .when(!self.selection.active(), |s| {
                s.invisible().group_hover("screenshot", |s| s.visible())
            })
            .child(toggle)
    }
}
