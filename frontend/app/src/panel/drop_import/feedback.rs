// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::RootView;
use crate::i18n::{interpolate, tr};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Div, ExternalPaths, FontWeight, Stateful, Window, WindowExt, div, h_flex,
    kit, motion, rems, v_flex,
};

const DROP_MASK_RATIO: f32 = 0.8;
const DROP_SQUARE_SIZE: f32 = 10.;
const DROP_EXPAND_RATIO: f32 = 0.08;

impl RootView {
    pub(in crate::panel) fn external_drop_mask(
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Stateful<Div>> {
        if !cx.has_active_drag() || window.has_active_dialog(cx) || window.has_active_sheet(cx) {
            return None;
        }
        let progress = motion::surface_progress("launcher-drop-enter", true, window, cx)?;
        let scale = 1. - DROP_EXPAND_RATIO * (1. - progress);
        let radii = kit::component::window_corner_radii(window, cx);
        let prompt = h_flex()
            .debug_selector(|| "launcher-drop-square".into())
            .size(rems(DROP_SQUARE_SIZE * scale))
            .justify_center()
            .border_2()
            .border_color(cx.theme().foreground)
            .text_color(cx.theme().foreground)
            .text_lg()
            .font_weight(FontWeight::SEMIBOLD)
            .child(
                div()
                    .debug_selector(|| "launcher-drop-label".into())
                    .child(tr(cx, "drop.release")),
            );
        Some(
            v_flex()
                .absolute()
                .inset_0()
                .rounded_tl(radii.top_left)
                .rounded_tr(radii.top_right)
                .rounded_bl(radii.bottom_left)
                .rounded_br(radii.bottom_right)
                .items_center()
                .justify_center()
                .bg(cx.theme().background.opacity(DROP_MASK_RATIO))
                .opacity(0.)
                .id("launcher-drop-mask")
                .drag_over::<ExternalPaths>(move |style, _, _, _| style.opacity(progress))
                .child(prompt),
        )
    }

    pub(super) fn finish_drop(
        &mut self,
        report: axlauncher_core::desktop::content::LocalReport,
        label: &str,
        cx: &App,
    ) {
        let count = report.installed().to_string();
        let skipped = report.skipped();
        if let Some(first) = skipped.first() {
            self.show_operation_error(interpolate(
                tr(cx, "drop.partial"),
                &[
                    ("count", &count),
                    ("instance", label),
                    ("skipped", &skipped.len().to_string()),
                    ("name", first),
                ],
            ));
        } else {
            self.show_operation_success(interpolate(
                tr(cx, "drop.success"),
                &[("count", &count), ("instance", label)],
            ));
        }
    }

    pub(super) fn show_skipped(&mut self, skipped: Vec<String>, cx: &App) {
        if let Some(first) = skipped.first() {
            self.show_operation_error(interpolate(
                tr(cx, "drop.unknown"),
                &[("count", &skipped.len().to_string()), ("name", first)],
            ));
        }
    }
}
