// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A reversible settings flyout that stays inside the visible map.

use super::{
    SeedMap,
    panels::{EDGE, floating},
};
use crate::i18n::tr;
use axlauncher_core::desktop::seed_map::Dimension;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, Context, Disableable, IconName, Label, QuietSwitch, SurfaceLevels, Window, div,
    h_flex, motion, px, square_icon_button,
};

impl SeedMap {
    fn setting_row(
        &self,
        label: &'static str,
        id: &'static str,
        on: bool,
        disabled: bool,
        cx: &Context<'_, Self>,
        set: fn(&mut Self, bool),
    ) -> AnyElement {
        h_flex()
            .mt_3()
            .justify_between()
            .gap_4()
            .text_sm()
            .child(Label::new(tr(cx, label)).id(label))
            .child(
                QuietSwitch::new(id, tr(cx, label), on)
                    .hide_label()
                    .disabled(disabled)
                    .on_change(cx.listener(move |this, enabled, _, cx| {
                        set(this, *enabled);
                        this.generate(cx);
                    })),
            )
            .into_any_element()
    }

    fn settings_header(&self, cx: &Context<'_, Self>) -> AnyElement {
        let close = square_icon_button(
            "map-settings-close",
            IconName::Close,
            tr(cx, "seed-map.close-panel"),
            false,
            cx,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.chrome.settings_open = false;
            cx.notify();
        }));
        h_flex()
            .justify_between()
            .child(
                Label::new(tr(cx, "seed-map.settings"))
                    .text_sm()
                    .font_weight(axlauncher_ui::FontWeight::BOLD),
            )
            .child(close)
            .into_any_element()
    }

    pub(in crate::seed_map) fn map_flyout(
        &self,
        width: f32,
        progress: f32,
        cx: &axlauncher_ui::App,
    ) -> (
        axlauncher_ui::Div,
        axlauncher_ui::Pixels,
        axlauncher_ui::Pixels,
    ) {
        let viewport = self.camera.bounds.size;
        let bottom = if self.short_map() { EDGE } else { 80. };
        let top = if self.short_map() { EDGE } else { 28. };
        let height = (f32::from(viewport.height) - bottom - top).clamp(72., 448.);
        let panel = floating(cx)
            .right(px(EDGE))
            .opacity(progress)
            .w((viewport.width - px(EDGE * 2.)).max(px(0.)).min(px(width)))
            .max_h(px(height))
            .p_3();
        (panel, px(height), px(bottom - 8. * (1. - progress)))
    }

    pub(in crate::seed_map) fn scroll_flyout(
        panel: axlauncher_ui::Div,
        id: impl Into<axlauncher_ui::ElementId>,
    ) -> axlauncher_ui::Stateful<axlauncher_ui::Div> {
        panel.id(id).overflow_y_scroll()
    }

    pub(in crate::seed_map) fn settings_panel(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        let open = self.chrome.settings_open;
        let progress = motion::surface_progress("seed-map-settings", open, window, cx)?;
        let (panel, _, bottom) = self.map_flyout(288., progress, cx);
        let surfaces = SurfaceLevels::current(cx);
        let panel = Self::scroll_flyout(panel.bottom(bottom), "map-settings-panel")
            .child(self.settings_header(cx))
            .child(self.setting_row(
                "seed-map.chunk-coordinates",
                "map-chunk-grid",
                self.chrome.chunk_grid,
                false,
                cx,
                |this, on| this.chrome.chunk_grid = on,
            ))
            .child(self.setting_row(
                "seed-map.contours",
                "map-contours",
                self.contours,
                self.dimension == Dimension::Nether,
                cx,
                |this, on| this.contours = on,
            ))
            .child(
                div()
                    .mt_3()
                    .pt_3()
                    .border_t_1()
                    .border_color(surfaces.border)
                    .child(self.saved_markers(cx)),
            );
        Some(
            panel
                .when(!open, |panel| {
                    panel.child(div().absolute().inset_0().occlude())
                })
                .into_any_element(),
        )
    }
}
