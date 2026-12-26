// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Start screen: the create and import entry points plus recently edited designs.

use super::BannerDesigner;
use super::widgets::{banner_preview, color_swatch};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Context, DesignIcon, Div, FontWeight, Icon, PageLayout, SurfaceLevels,
    div, h_flex, library, page_scroll, primary_button, px, secondary_button, square_icon_button,
    v_flex,
};

impl BannerDesigner {
    pub(super) fn start(&self, layout: PageLayout, cx: &mut Context<'_, Self>) -> AnyElement {
        let mut body = layout.body().gap_4();
        body = body.child(self.empty_state(cx));
        if !self.recent.is_empty() {
            body = body.child(self.recent_section(cx));
        }
        page_scroll("banner-designer-start", body).into_any_element()
    }

    fn empty_state(&self, cx: &Context<'_, Self>) -> Div {
        let surfaces = SurfaceLevels::current(cx);
        v_flex()
            .w_full()
            .items_center()
            .gap_3()
            .rounded_xl()
            .border_1()
            .border_color(surfaces.border)
            .bg(surfaces.card)
            .py(px(44.))
            .px_6()
            .child(
                Icon::new(DesignIcon::Palette)
                    .size(px(28.))
                    .text_color(cx.theme().muted_foreground),
            )
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr(cx, "banner-designer.empty.heading")),
            )
            .child(
                div()
                    .max_w(px(440.))
                    .text_center()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(cx, "banner-designer.empty.description")),
            )
            .child(
                h_flex()
                    .pt_2()
                    .gap_2()
                    .child(
                        primary_button("banner-create", false, cx)
                            .icon(DesignIcon::Plus)
                            .label(tr(cx, "banner-designer.create"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.show_create(window, cx)),
                            ),
                    )
                    .child(
                        secondary_button("banner-import", false, cx)
                            .icon(DesignIcon::Download)
                            .label(tr(cx, "banner-designer.import"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.show_import(window, cx)),
                            ),
                    ),
            )
    }

    fn recent_section(&self, cx: &Context<'_, Self>) -> Div {
        let surfaces = SurfaceLevels::current(cx);
        let mut rows = v_flex()
            .w_full()
            .rounded_lg()
            .overflow_hidden()
            .border_1()
            .border_color(surfaces.border)
            .bg(surfaces.card);
        for index in 0..self.recent.len() {
            rows = rows.child(self.recent_row(index, cx));
        }
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr(cx, "banner-designer.recent")),
                    )
                    .child(
                        library::button("banner-clear-recent", library::Tone::Plain, cx)
                            .compact()
                            .icon(DesignIcon::Trash)
                            .label(tr(cx, "banner-designer.clear-recent"))
                            .on_click(cx.listener(|this, _, _, cx| this.clear_recent(cx))),
                    ),
            )
            .child(rows)
    }

    fn recent_row(&self, index: usize, cx: &Context<'_, Self>) -> Div {
        let surfaces = SurfaceLevels::current(cx);
        let Some(record) = self.recent.get(index) else {
            return div();
        };
        let main = BannerDesigner::recent_main(self, index, &record.design, cx);
        let remove_id = record.id.clone();
        h_flex()
            .px_3()
            .gap_2()
            .items_center()
            .when(index > 0, |row| {
                row.border_t_1().border_color(surfaces.border)
            })
            .hover(move |style| style.bg(surfaces.raised))
            .child(main)
            .child(
                square_icon_button(
                    ("banner-recent-remove", index),
                    DesignIcon::X,
                    tr(cx, "banner-designer.remove-recent"),
                    false,
                    cx,
                )
                .on_click(
                    cx.listener(move |this, _, _, cx| this.remove_recent(remove_id.clone(), cx)),
                ),
            )
    }
}

impl BannerDesigner {
    fn recent_main(
        this: &Self,
        index: usize,
        design: &axlauncher_core::desktop::banner_designer::BannerDesign,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let base = design.base_color;
        let color_name = tr(cx, super::names::color_key(base));
        h_flex()
            .id(("banner-recent", index))
            .flex_1()
            .min_w_0()
            .py_2()
            .gap_3()
            .items_center()
            .cursor_pointer()
            .child(banner_preview(&this.images, design, 1, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(color_swatch(base, 12., cx))
                            .child(
                                div()
                                    .truncate()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(color_name),
                            ),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(Self::pattern_count_label(design.layers.len(), cx)),
                    ),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_recent(index, cx);
                window.focus(&this.focus, cx);
            }))
            .into_any_element()
    }
}
