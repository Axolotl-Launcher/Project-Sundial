// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Large structures have hundreds of parts. Keep their engine IDs stable while
//! drawing just the visible rows, with the portal room first for strongholds.

use super::{Action, Inspector, Tab, view::PREVIEW_ASPECT};
use crate::i18n::tr;
use axlauncher_core::desktop::seed_map::{Layout, Part};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Context, Label, ListAlignment, ListOffset, ListState, Scrollbar,
    Window, canvas, div, kit::list, px, v_flex,
};
use std::sync::Arc;

/// Reserve room for the actions, view controls and at least one part.
const CONTROL_SPACE: f32 = 360.;

pub(super) fn scroll() -> ListState {
    ListState::new(0, ListAlignment::Top, px(80.))
}

/// The layout tab explains heights the engine cannot place in the world.
fn height_note(layout: &Layout, cx: &axlauncher_ui::App) -> Option<AnyElement> {
    let insight = &layout.insight;
    let key = if insight.has_limit("relative_height") {
        "seed-map.details.relative-height"
    } else if insight.has_limit("height_placeholder") {
        "seed-map.details.height"
    } else {
        return None;
    };
    Some(
        Label::new(tr(cx, key))
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .into_any_element(),
    )
}

impl Inspector {
    pub(super) fn install_layout(&mut self, layout: Layout, cx: &mut Context<'_, Self>) {
        self.slice = Self::slice_slider(&layout, cx);
        self.part_order = (0..layout.parts.len()).collect();
        self.part_order.sort_by_key(|&id| !layout.parts[id].portal);
        // The caption and expandable details bookend the part rows.
        self.part_scroll.reset(self.part_order.len() + 2);
        self.layout = Some(Arc::new(layout));
        self.reveal_part(self.orbit.focus);
    }

    pub(super) fn set_focus(
        &mut self,
        index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        cx.emit(Action::Focus(index));
        self.focus_quietly(index, window, cx);
    }

    /// Map selections already update the map, so only change the inspector here.
    pub(super) fn focus_quietly(
        &mut self,
        index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.reveal_part(index);
        self.orbit.focus = index;
        self.orbit.zoom = 1.;
        self.orbit.pan = [0.; 3];
        self.tab = Tab::Layout;
        self.reset_slice(window, cx);
        self.redraw(cx);
    }

    fn reveal_part(&self, index: Option<usize>) {
        if self.compact || index.is_none() {
            self.part_scroll.scroll_to(ListOffset::default());
        } else if let Some(row) = self.part_order.iter().position(|&id| Some(id) == index) {
            self.part_scroll.scroll_to(ListOffset {
                item_ix: row + 1,
                offset_in_item: px(0.),
            });
        }
    }

    fn part_caption(&self, layout: &Layout, cx: &Context<'_, Self>) -> AnyElement {
        let kind = if layout.blocks.is_empty() {
            "seed-map.piece-model"
        } else {
            "seed-map.block-model"
        };
        let caption = if layout.parts.is_empty() {
            tr(cx, "seed-map.no-layout").to_owned()
        } else {
            format!(
                "{} · {} {}",
                tr(cx, kind),
                layout.parts.len(),
                tr(cx, "seed-map.parts")
            )
        };
        v_flex()
            .gap_2()
            .child(Label::new(caption).text_sm())
            .children(height_note(layout, cx))
            .children(self.template_note(layout, cx))
            .into_any_element()
    }

    fn part(&self, index: usize, part: &Part, cx: &Context<'_, Self>) -> AnyElement {
        let selected = self.orbit.focus == Some(index);
        let [x, y, z] = part.min;
        let title = if part.portal {
            format!(
                "{} · {} / 12",
                tr(cx, "seed-map.portal"),
                part.eyes.map_or_else(|| "?".into(), |n| n.to_string())
            )
        } else {
            let variant = self
                .layout
                .as_ref()
                .and_then(|layout| layout.insight.variant());
            super::labels::piece(self.marker.kind, &part.name, variant.as_ref(), cx)
        };
        let hover = cx.theme().muted;
        v_flex()
            .id(("structure-part", index))
            .w_full()
            .flex_shrink_0()
            .px_2()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .hover(move |r| r.bg(hover))
            .when(selected, |r| r.bg(hover))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.set_focus((!selected).then_some(index), window, cx);
            }))
            .child(Label::new(title).text_sm().truncate())
            .child(
                Label::new(format!("X {x}   Y {y}   Z {z}"))
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            )
            .into_any_element()
    }
    fn template_note(&self, layout: &Layout, cx: &Context<'_, Self>) -> Option<AnyElement> {
        if layout.blocks.is_empty() || !self.marker.kind.has_jigsaw_layout() {
            return None;
        }
        Some(
            Label::new(tr(cx, "seed-map.jigsaw.template-note"))
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .into_any_element(),
        )
    }

    fn part_row(&self, row: usize, window: &mut Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let Some(layout) = self.layout.as_deref() else {
            return div().into_any_element();
        };
        let wrapper = v_flex().w_full().gap_2().pb_2();
        if row == 0 {
            return wrapper
                .children(
                    self.compact
                        .then(|| self.layout_controls(layout, window, cx)),
                )
                .child(self.part_caption(layout, cx))
                .into_any_element();
        }
        if let Some(&id) = self.part_order.get(row - 1) {
            return wrapper
                .child(self.part(id, &layout.parts[id], cx))
                .into_any_element();
        }
        wrapper
            .child(self.capabilities(layout, cx))
            .child(self.footer(&layout.insight, cx))
            .into_any_element()
    }

    pub(super) fn body(
        &self,
        layout: &Layout,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let resize = cx.listener(|this, next: &bool, _, cx| {
            this.compact = *next;
            this.part_scroll.remeasure();
            this.reveal_part(this.orbit.focus);
            cx.notify();
        });
        let rows = list(
            self.part_scroll.clone(),
            cx.processor(|this, row, window, cx| this.part_row(row, window, cx)),
        )
        .size_full();
        let list = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(rows)
            .child(
                div()
                    .absolute()
                    .right_0()
                    .top_0()
                    .bottom_0()
                    .w(Scrollbar::width())
                    .child(Scrollbar::vertical(&self.part_scroll).viewport_from_layout()),
            );
        v_flex()
            .id("structure-body")
            .relative()
            .flex_1()
            .min_h_0()
            .gap_2()
            .child(pane_probe(self.compact, resize))
            .when(!self.compact, |column| {
                column.child(self.layout_controls(layout, window, cx))
            })
            .child(list)
            .into_any_element()
    }
}

/// Short panes scroll the preview with the list so every control stays reachable.
fn pane_probe(
    compact: bool,
    resize: impl FnOnce(&bool, &mut Window, &mut axlauncher_ui::App) + 'static,
) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let width = f32::from(bounds.size.width);
            let next = f32::from(bounds.size.height) < width / PREVIEW_ASPECT + CONTROL_SPACE;
            if compact != next {
                window.defer(cx, move |window, cx| resize(&next, window, cx));
            }
        },
        |_, (), _, _| {},
    )
    .absolute()
    .size_full()
}
