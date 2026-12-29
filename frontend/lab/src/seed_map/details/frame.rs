// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The inspector frame: header, tabs and the tab content each tab shows.

use super::{Inspector, Tab};
use crate::{i18n::tr, seed_map::features};
use axlauncher_core::desktop::seed_map::Layout;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Context, IconName, IntoElement, Label, QuietTabs, Render,
    ScrollableElement, Window, div, h_flex,
    kit::base::{Transition, transition},
    motion, px, skeleton_block, skeleton_group, skeleton_line, square_icon_button, v_flex,
};

impl Inspector {
    fn header(&self, cx: &Context<'_, Self>) -> AnyElement {
        let title = features::marker_title(self.marker, cx);
        let [x, z] = self.marker.at;
        let version = self.inputs.version;
        let (icon, action) = if self.area_source.is_some() {
            (IconName::ArrowLeft, "seed-map.area.back")
        } else {
            (IconName::Close, "seed-map.details.close")
        };
        let close = square_icon_button("close-structure", icon, tr(cx, action), false, cx)
            .on_click(cx.listener(|this, _, _, cx| this.close(cx)));
        h_flex()
            .flex_shrink_0()
            .justify_between()
            .when(self.area_source.is_some(), |row| row.flex_row_reverse())
            .gap_3()
            .pb_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        Label::new(title)
                            .font_weight(axlauncher_ui::FontWeight::BOLD)
                            .truncate(),
                    )
                    .child(
                        Label::new(format!("{version} · {x}, {z}"))
                            .text_xs()
                            .text_color(cx.theme().muted_foreground),
                    ),
            )
            .children(self.resize_button(cx))
            .when(self.expanded_width.is_none(), |row| row.child(close))
            .into_any_element()
    }

    fn tab_index(&self) -> usize {
        match self.tab {
            Tab::Overview => 0,
            Tab::Layout => 1,
            Tab::Loot => 2,
        }
    }

    fn tabs(&self, cx: &Context<'_, Self>) -> AnyElement {
        QuietTabs::segmented("structure-tabs")
            .tab(None, tr(cx, "seed-map.details.overview"))
            .tab(None, tr(cx, "seed-map.details.layout"))
            .tab(None, tr(cx, "seed-map.details.loot"))
            .selected_index(self.tab_index())
            .on_change(cx.listener(|this, index, _, cx| {
                let tab = match *index {
                    0 => Tab::Overview,
                    1 => Tab::Layout,
                    _ => Tab::Loot,
                };
                this.set_tab(tab, cx);
            }))
            .into_any_element()
    }

    fn unsupported(&self, cx: &Context<'_, Self>) -> AnyElement {
        div()
            .p_3()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(tr(cx, "seed-map.details.unsupported"))
            .into_any_element()
    }

    /// The model and loot filters stay in view while their lists scroll.
    fn content(
        &self,
        layout: &Layout,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        if !layout.insight.supported {
            return v_flex()
                .gap_3()
                .child(self.actions(window, cx))
                .child(self.unsupported(cx))
                .into_any_element();
        }
        let column = v_flex().flex_1().min_h_0().gap_3().child(self.tabs(cx));
        let body = v_flex().flex_1().min_h_0().gap_3();
        let body = if self.tab == Tab::Layout {
            body.child(self.body(layout, window, cx))
        } else if self.tab == Tab::Loot && layout.insight.containers().next().is_some() {
            body.child(self.loot_tab(cx))
        } else {
            let tab = match self.tab {
                Tab::Loot => self.loot_tab(cx),
                _ => self.overview(&layout.insight, cx),
            };
            body.child(
                v_flex()
                    .id("structure-scroll")
                    .flex_1()
                    .min_h_0()
                    .gap_3()
                    .overflow_y_scrollbar()
                    .child(self.actions(window, cx))
                    .child(self.capabilities(layout, cx))
                    .child(tab)
                    .child(self.footer(&layout.insight, cx)),
            )
        };
        column
            .overflow_hidden()
            .child(motion::slide_pane(
                body,
                "structure-tab-content",
                self.tab_index(),
            ))
            .into_any_element()
    }
}

fn loading(cx: &axlauncher_ui::App) -> AnyElement {
    let label = tr(cx, "seed-map.details.loading");
    skeleton_group("structure-loading", label)
        .flex_1()
        .min_h_0()
        .gap_3()
        .child(
            Label::new(label)
                .text_sm()
                .text_color(cx.theme().muted_foreground),
        )
        .child(skeleton_block(cx).w_full().h_8())
        .child(skeleton_line("structure-placeholder-heading", 0.58, cx))
        .child(skeleton_line("structure-placeholder-text", 0.82, cx))
        .child(
            skeleton_block(cx)
                .w_full()
                .min_h_0()
                .flex_1()
                .max_h(px(96.)),
        )
        .into_any_element()
}

impl Render for Inspector {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        if let Some(width) = self.expanded_width
            && let Some(layout) = &self.layout
        {
            let page = v_flex()
                .size_full()
                .min_h_0()
                .gap_2()
                .child(self.header(cx))
                .child(self.large_preview(layout, width, window, cx));
            return motion::unfold_above(page, "inspect-expanded", px(6.)).into_any_element();
        }
        if self.layout.is_some() {
            self.sync_loot_select(window, cx);
        }
        let progress = transition(
            "structure-loaded",
            if self.layout.is_some() { 1_f32 } else { 0. },
            Transition::new(motion::SWAP_DURATION).easing(motion::DECELERATE_MID),
            window,
            cx,
        );
        let mut panel = v_flex()
            .id("structure-inspector")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .border_l_1()
            .border_color(cx.theme().border)
            .p_3()
            .gap_3()
            .child(self.header(cx));
        if let Some(layout) = self.layout.clone() {
            panel = panel.child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .opacity(progress)
                    .child(self.content(&layout, window, cx)),
            );
        } else if let Some(error) = &self.error {
            panel = panel
                .child(Label::new(tr(cx, "seed-map.details.failed")).text_sm())
                .child(
                    Label::new(tr(cx, crate::seed_map::query_message(*error)))
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                );
        } else {
            panel = panel.child(loading(cx));
        }
        motion::unfold_above(panel, "inspect-structure", px(8.)).into_any_element()
    }
}
