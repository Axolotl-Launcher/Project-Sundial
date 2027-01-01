// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{ImageViewer, MAX_ZOOM, ZoomAction};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Button, ButtonVariants, Context, Disableable, IconName, IntoElement, Sizable,
    WindowExt, div, h_flex,
};

impl ImageViewer {
    pub(super) fn toolbar(&self, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let layout = self.layout.get();
        let zoom = self.transform.level(layout);
        h_flex()
            .id("image-preview-toolbar")
            .occlude()
            .absolute()
            .top_2()
            .right_2()
            .gap_1()
            .p_1()
            .rounded(theme.radius_lg)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .child(
                toolbar_button("zoom-out", IconName::Minus, "Zoom out")
                    .disabled(zoom <= layout.minimum_zoom())
                    .on_click(cx.listener(|view, _, _, cx| view.zoom(ZoomAction::Out, cx))),
            )
            .child(
                Button::new("fit-image")
                    .small()
                    .ghost()
                    .label("Fit")
                    .tooltip("Fit image to window")
                    .on_click(cx.listener(|view, _, _, cx| view.zoom(ZoomAction::Fit, cx))),
            )
            .child(
                toolbar_button("zoom-in", IconName::Plus, "Zoom in")
                    .disabled(zoom >= MAX_ZOOM)
                    .on_click(cx.listener(|view, _, _, cx| view.zoom(ZoomAction::In, cx))),
            )
            .child(
                toolbar_button(
                    "close-image-preview",
                    IconName::Close,
                    "Close image preview",
                )
                .on_click(|_, window, cx| window.close_dialog(cx)),
            )
    }

    pub(super) fn caption(&self, cx: &App) -> impl IntoElement + use<> {
        let theme = cx.theme();
        h_flex()
            .absolute()
            .bottom_2()
            .left_2()
            .right_2()
            .justify_center()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .rounded(theme.radius)
                    .bg(theme.popover)
                    .text_color(theme.popover_foreground)
                    .text_sm()
                    .px_2()
                    .py_1()
                    .child(self.name.clone()),
            )
    }
}

fn toolbar_button(id: &'static str, icon: IconName, label: &'static str) -> Button {
    Button::new(id)
        .small()
        .ghost()
        .icon(icon)
        .accessibility_label(label)
        .tooltip(label)
}
