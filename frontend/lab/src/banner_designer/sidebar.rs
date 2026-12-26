// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Editor sidebar: exit and history, tool shortcuts, and the reorderable layer list.

use super::BannerDesigner;
use crate::i18n::{tr, tr_args};
use axlauncher_core::desktop::banner_designer::{BannerDesign, MAX_BANNER_LAYERS};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Context, DesignIcon, Div, FontWeight, ScrollableElement,
    StatefulInteractiveElement, SurfaceLevels, TagKind, canvas, div, h_flex, primary_button, px,
    secondary_button, tag, v_flex,
};

impl BannerDesigner {
    pub(super) fn sidebar(&self, design: &BannerDesign, width: f32, cx: &Context<'_, Self>) -> Div {
        BannerDesigner::sidebar_view(self, design, width, cx)
    }
}

impl BannerDesigner {
    fn sidebar_view(this: &Self, design: &BannerDesign, width: f32, cx: &Context<'_, Self>) -> Div {
        let surfaces = SurfaceLevels::current(cx);
        v_flex()
            .debug_selector(|| "banner-sidebar".into())
            .w(px(width))
            .h_full()
            .min_h_0()
            .flex_shrink_0()
            .rounded_xl()
            .border_1()
            .border_color(surfaces.border)
            .bg(surfaces.card)
            .overflow_hidden()
            .child(BannerDesigner::sidebar_header(this, design, cx))
            .child(BannerDesigner::tools_section(cx))
            .child(BannerDesigner::layers_section(this, design, cx))
    }
}

impl BannerDesigner {
    fn sidebar_header(this: &Self, design: &BannerDesign, cx: &Context<'_, Self>) -> Div {
        let surfaces = SurfaceLevels::current(cx);
        let _ = this;
        h_flex()
            .flex_shrink_0()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(surfaces.border)
            .child(
                secondary_button("banner-exit", false, cx)
                    .compact()
                    .icon(DesignIcon::House)
                    .label(tr(cx, "banner-designer.exit"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.exit_editor(cx);
                        window.focus(&this.focus, cx);
                    })),
            )
            .child(div().flex_1())
            .child(tag(
                ("banner-base-tag", design.base_color as usize),
                TagKind::Neutral,
                tr(cx, super::names::color_key(design.base_color)),
                cx,
            ))
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(Self::pattern_count_label(design.layers.len(), cx)),
            )
    }
}

fn tool_tile(
    id: &'static str,
    icon: DesignIcon,
    key: &'static str,
    cx: &App,
) -> axlauncher_ui::Button {
    secondary_button(id, false, cx)
        .compact()
        .icon(icon)
        .label(tr(cx, key))
        .w_full()
}

impl BannerDesigner {
    fn tools_section(cx: &Context<'_, Self>) -> Div {
        let surfaces = SurfaceLevels::current(cx);
        v_flex()
            .flex_shrink_0()
            .gap_2()
            .px_3()
            .py_3()
            .border_b_1()
            .border_color(surfaces.border)
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(cx, "banner-designer.tools")),
            )
            .child(Self::tool_grid(cx))
    }

    fn tool_grid(cx: &Context<'_, Self>) -> Div {
        div()
            .grid()
            .grid_cols(2)
            .gap_2()
            .child(
                tool_tile(
                    "banner-tool-import",
                    DesignIcon::Download,
                    "banner-designer.tools.import",
                    cx,
                )
                .on_click(cx.listener(|this, _, window, cx| this.show_import(window, cx))),
            )
            .child(
                tool_tile(
                    "banner-tool-export",
                    DesignIcon::Upload,
                    "banner-designer.tools.export",
                    cx,
                )
                .on_click(cx.listener(|this, _, window, cx| this.show_export(window, cx))),
            )
            .child(
                tool_tile(
                    "banner-tool-base",
                    DesignIcon::Palette,
                    "banner-designer.tools.base-color",
                    cx,
                )
                .on_click(cx.listener(|this, _, window, cx| this.show_base_color(window, cx))),
            )
            .child(
                tool_tile(
                    "banner-tool-replace",
                    DesignIcon::Paintbrush,
                    "banner-designer.tools.replace-colors",
                    cx,
                )
                .on_click(cx.listener(|this, _, window, cx| this.show_replace_colors(window, cx))),
            )
    }

    fn layers_section(this: &Self, design: &BannerDesign, cx: &Context<'_, Self>) -> Div {
        let surfaces = SurfaceLevels::current(cx);
        let at_limit = design.at_layer_limit();
        let max = MAX_BANNER_LAYERS.to_string();
        let count = design.layers.len().to_string();
        let add = primary_button("banner-add-layer", at_limit, cx)
            .compact()
            .icon(DesignIcon::Plus)
            .label(tr(cx, "banner-designer.layers.add"))
            .when(at_limit, |button| {
                button.tooltip(tr_args(
                    cx,
                    "banner-designer.layers.limit",
                    &[("max", &max)],
                ))
            })
            .on_click(cx.listener(|this, _, window, cx| this.show_layer_editor(None, window, cx)));
        let header = Self::layers_header(&count, &max, add, cx);
        if design.layers.is_empty() {
            let area = div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(Self::empty_layers(surfaces, cx));
            return v_flex().flex_1().min_h_0().child(header).child(area);
        }
        let bounds = this.layer_bounds.clone();
        let probe = canvas(move |area, _, _| bounds.set(area), |_, (), _, _| {})
            .absolute()
            .size_full();
        let list = v_flex()
            .id("banner-layers")
            .size_full()
            .px_3()
            .pb_3()
            .gap_2()
            .track_scroll(&this.layer_scroll)
            .overflow_y_scrollbar()
            .children(Self::layer_slots(this, design, cx));
        let area = div().relative().flex_1().min_h_0().child(probe).child(list);
        v_flex().flex_1().min_h_0().child(header).child(area)
    }
}

impl BannerDesigner {
    fn empty_layers(surfaces: SurfaceLevels, cx: &Context<'_, Self>) -> Div {
        div().px_3().pb_3().child(
            div()
                .rounded_md()
                .border_1()
                .border_dashed()
                .border_color(surfaces.border)
                .p_4()
                .text_center()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(tr(cx, "banner-designer.layers.empty")),
        )
    }
}

impl BannerDesigner {
    fn layers_header(
        count: &str,
        max: &str,
        add: axlauncher_ui::Button,
        cx: &Context<'_, Self>,
    ) -> Div {
        h_flex()
            .flex_shrink_0()
            .justify_between()
            .items_start()
            .gap_2()
            .px_3()
            .pt_3()
            .pb_2()
            .child(
                v_flex()
                    .min_w_0()
                    .gap_1()
                    .child(
                        h_flex()
                            .items_baseline()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().muted_foreground)
                                    .child(tr(cx, "banner-designer.layers")),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(tr_args(
                                        cx,
                                        "banner-designer.layers.count",
                                        &[("count", count), ("max", max)],
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .line_height(px(15.))
                            .text_color(cx.theme().muted_foreground)
                            .child(tr(cx, "banner-designer.layers.hint")),
                    ),
            )
            .child(add)
    }
}
