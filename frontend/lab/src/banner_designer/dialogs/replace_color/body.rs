// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Replace colors dialog body: color usage, target swatches and live preview.

use crate::banner_designer::BannerDesigner;
use crate::banner_designer::widgets::{color_grid, color_swatch, framed_preview, section};
use crate::i18n::tr;
use axlauncher_core::desktop::banner_designer::{
    BannerColorReplaceOptions, BannerColorUsage, BannerDesign, DyeColor, replace_banner_colors,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, DesignIcon, Div, FontWeight, Icon, QuietSwitch, SurfaceLevels,
    WeakEntity, div, h_flex, px, v_flex,
};

impl BannerDesigner {
    pub(crate) fn replace_body(
        this: &Self,
        design: &BannerDesign,
        usage: Vec<BannerColorUsage>,
        toggle: axlauncher_ui::Button,
        view: WeakEntity<Self>,
        cx: &App,
    ) -> Div {
        let surfaces = SurfaceLevels::current(cx);
        let mut body = v_flex()
            .gap_4()
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(cx, "banner-designer.replace-color.description")),
            )
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().muted_foreground)
                                    .child(tr(cx, "banner-designer.replace-color.colors-in-use")),
                            )
                            .when(usage.len() > 1, |row| row.child(toggle)),
                    )
                    .child(BannerDesigner::usage_rows_view(
                        this,
                        design,
                        &usage,
                        view.clone(),
                        cx,
                    )),
            );
        if this.replace_selected.contains(&design.base_color) {
            body = body.child(BannerDesigner::include_base_row(this, view.clone(), cx));
        }
        if !usage.is_empty() {
            body = body.child(BannerDesigner::replace_target_section(
                this, design, view, cx,
            ));
        }
        let _ = surfaces;
        body
    }
}

impl BannerDesigner {
    fn include_base_row(this: &Self, view: WeakEntity<Self>, cx: &App) -> Div {
        let surfaces = SurfaceLevels::current(cx);
        let label = tr(cx, "banner-designer.replace-color.include-base");
        let switch = QuietSwitch::new("banner-replace-base", label, this.replace_include_base)
            .hide_label()
            .on_change(move |next, _, cx| BannerDesigner::set_include_base(&view, *next, cx));
        h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .gap_3()
            .px_3()
            .py_2()
            .rounded_md()
            .border_1()
            .border_color(surfaces.border)
            .bg(surfaces.raised)
            .child(div().text_sm().child(label))
            .child(switch)
    }
}

impl BannerDesigner {
    pub(crate) fn set_include_base(view: &WeakEntity<Self>, include: bool, cx: &mut App) {
        if let Some(entity) = view.upgrade() {
            entity.update(cx, |this, cx| this.set_replace_include_base(include, cx));
        }
    }
}

impl BannerDesigner {
    fn replace_target_section(
        this: &Self,
        design: &BannerDesign,
        view: WeakEntity<Self>,
        cx: &App,
    ) -> Div {
        let options = BannerColorReplaceOptions {
            colors: this.replace_selected.clone(),
            target: this.replace_target,
            include_base: Some(this.replace_include_base),
        };
        let preview = replace_banner_colors(design, &options).unwrap_or_else(|| design.clone());
        section("banner-designer.replace-color.replace-with", cx).child(
            h_flex()
                .items_start()
                .gap_3()
                .child(div().flex_1().min_w_0().child(color_grid(
                    "banner-replace-target",
                    this.replace_target,
                    &this.items,
                    false,
                    move |color, _, cx| BannerDesigner::pick_replace_target(&view, color, cx),
                    cx,
                )))
                .child(framed_preview(&this.images, &preview, 4, cx)),
        )
    }
}

impl BannerDesigner {
    pub(crate) fn pick_replace_target(view: &WeakEntity<Self>, color: DyeColor, cx: &mut App) {
        if let Some(entity) = view.upgrade() {
            entity.update(cx, |this, cx| this.set_replace_target(color, cx));
        }
    }
}

impl BannerDesigner {
    fn usage_rows_view(
        this: &Self,
        design: &BannerDesign,
        usage: &[BannerColorUsage],
        view: WeakEntity<Self>,
        cx: &App,
    ) -> Div {
        let surfaces = SurfaceLevels::current(cx);
        if usage.is_empty() {
            return div()
                .rounded_md()
                .border_1()
                .border_dashed()
                .border_color(surfaces.border)
                .p_4()
                .text_center()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(tr(cx, "banner-designer.replace-color.empty"));
        }
        let mut list = v_flex().gap(px(6.));
        for row in usage {
            list = list.child(BannerDesigner::usage_row(
                this,
                design,
                *row,
                view.clone(),
                cx,
            ));
        }
        list
    }
}

impl BannerDesigner {
    pub(crate) fn usage_checkbox(selected: bool, cx: &App) -> Div {
        let surfaces = SurfaceLevels::current(cx);
        div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(16.))
            .flex_shrink_0()
            .rounded(px(4.))
            .border_1()
            .border_color(if selected {
                cx.theme().primary
            } else {
                cx.theme().foreground.opacity(0.25)
            })
            .bg(if selected {
                cx.theme().primary
            } else {
                surfaces.raised
            })
            .when(selected, |box_| {
                box_.child(
                    Icon::new(DesignIcon::Check)
                        .size(px(12.))
                        .text_color(cx.theme().primary_foreground),
                )
            })
    }
}

impl BannerDesigner {
    fn usage_trailing(row: BannerColorUsage, cx: &App) -> String {
        let mut trailing = Self::layer_count_label(row.layers, cx);
        if row.base {
            trailing.push_str(" · ");
            trailing.push_str(tr(cx, "banner-designer.replace-color.base-tag"));
        }
        trailing
    }
}

impl BannerDesigner {
    fn usage_row(
        this: &Self,
        design: &BannerDesign,
        row: BannerColorUsage,
        view: WeakEntity<Self>,
        cx: &App,
    ) -> AnyElement {
        let surfaces = SurfaceLevels::current(cx);
        let selected = this.replace_selected.contains(&row.color);
        let _ = design;
        h_flex()
            .id(("banner-replace-color", row.color as usize))
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .rounded_md()
            .border_1()
            .border_color(if selected {
                cx.theme().primary
            } else {
                surfaces.border
            })
            .bg(surfaces.raised)
            .cursor_pointer()
            .hover(move |style| style.bg(surfaces.overlay))
            .on_click(move |_, _, cx| BannerDesigner::pick_replace_color(&view, row.color, cx))
            .child(BannerDesigner::usage_checkbox(selected, cx))
            .child(color_swatch(row.color, 20., cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .child(tr(cx, crate::banner_designer::names::color_key(row.color))),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(BannerDesigner::usage_trailing(row, cx)),
            )
            .into_any_element()
    }
}

impl BannerDesigner {
    pub(crate) fn pick_replace_color(view: &WeakEntity<Self>, color: DyeColor, cx: &mut App) {
        if let Some(entity) = view.upgrade() {
            entity.update(cx, |this, cx| this.toggle_replace_color(color, cx));
        }
    }
}
