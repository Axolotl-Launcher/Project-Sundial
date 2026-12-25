// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Selection positions belong to one sorted, filtered snapshot.
use super::Screenshots;
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Context, DesignIcon, Div, ElementId, div,
    library::{Tone, button},
    px,
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Drag {
    pub(super) origin: axlauncher_ui::Point<axlauncher_ui::Pixels>,
    pub(super) base: BTreeSet<usize>,
    pub(super) area: Option<axlauncher_ui::Bounds<axlauncher_ui::Pixels>>,
}

#[derive(Default)]
pub(super) struct Selection {
    pub(super) positions: BTreeSet<usize>,
    pub(super) anchor: Option<usize>,
    pub(super) drag: Option<Drag>,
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

impl Screenshots {
    pub(super) fn screenshot_key(
        &mut self,
        event: &axlauncher_ui::KeyDownEvent,
        window: &mut axlauncher_ui::Window,
        cx: &mut Context<'_, Self>,
    ) {
        use axlauncher_ui::Focusable;
        if self.input.read(cx).focus_handle(cx).is_focused(window) {
            return;
        }
        let keys = &event.keystroke;
        match keys.key.as_str() {
            "a" if keys.modifiers.control || keys.modifiers.platform => self.select_all_visible(),
            "escape" if self.selection.active() => self.selection = Selection::default(),
            _ => return super::filters::shortcut(event, &self.input, window, cx),
        }
        cx.stop_propagation();
        cx.notify();
    }
}

#[derive(Default)]
pub(super) struct Snapshot {
    shots: BTreeMap<String, super::Screenshot>,
    anchor: Option<String>,
    exported: bool,
}

impl Snapshot {
    fn restore(&self, shot: &super::Screenshot, position: usize, selection: &mut Selection) {
        let key = shot.key();
        if !self
            .shots
            .get(&key)
            .is_some_and(|old| shot.same_capture(old))
        {
            return;
        }
        selection.positions.insert(position);
        if self.anchor.as_ref() == Some(&key) {
            selection.anchor = Some(position);
        }
    }
}

impl Screenshots {
    pub(super) fn selection_snapshot(&self) -> Snapshot {
        Snapshot {
            shots: self
                .selected()
                .into_iter()
                .map(|shot| (shot.key(), shot))
                .collect(),
            anchor: self
                .selection
                .anchor
                .and_then(|pos| self.at(pos))
                .map(super::Screenshot::key),
            exported: self.selection.exported,
        }
    }

    pub(super) fn restore_selection(&mut self, previous: Snapshot) {
        if previous.shots.is_empty() {
            return;
        }
        let mut selection = Selection::default();
        for position in self.timeline.expanded(self.visible.len()) {
            let shot = &self.gallery.screenshots[self.visible[position]];
            previous.restore(shot, position, &mut selection);
        }
        selection.exported = previous.exported && selection.positions.len() == previous.shots.len();
        self.selection = selection;
    }

    pub(super) fn select_all_visible(&mut self) {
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

    pub(super) fn toggle_section(&mut self, range: std::ops::Range<usize>) {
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

    pub(super) fn selection_toggle(&self, position: usize, cx: &Context<'_, Screenshots>) -> Div {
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
        .size(px(32.))
        .px_0()
        .flex_shrink_0()
        .icon(icon)
        .accessibility_label(tr(cx, "screenshots.select"))
        .on_click(
            cx.listener(move |view, event: &axlauncher_ui::ClickEvent, _, cx| {
                cx.stop_propagation();
                view.select(position, event.modifiers().shift);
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
