// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Layer list cards, the floating drag ghost and the drop-slot preview.

use super::BannerDesigner;
use super::widgets::{color_swatch, framed_preview};
use crate::i18n::tr;
use axlauncher_core::desktop::banner_designer::{BannerDesign, BannerLayer};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, CursorStyle, DesignIcon, Div, FontWeight, Icon,
    MouseButton, MouseDownEvent, SurfaceLevels, div, h_flex, px, square_icon_button, v_flex,
};

pub(super) fn layer_slots(
    this: &BannerDesigner,
    design: &BannerDesign,
    cx: &Context<'_, BannerDesigner>,
) -> Vec<AnyElement> {
    let total = design.layers.len();
    let display = design
        .layers
        .iter()
        .enumerate()
        .rev()
        .enumerate()
        .map(|(display_index, (application_index, layer))| {
            (display_index, application_index, *layer)
        })
        .collect::<Vec<_>>();
    let Some(drag) = this.drag.filter(|drag| drag.from < total) else {
        return display
            .into_iter()
            .map(|(display_index, application_index, layer)| {
                layer_card(
                    this,
                    design,
                    layer,
                    application_index,
                    display_index,
                    total - display_index,
                    cx,
                )
            })
            .collect();
    };
    let mut remaining = display
        .into_iter()
        .filter(|(display_index, _, _)| *display_index != drag.from);
    let mut slots = Vec::with_capacity(total);
    for slot in 0..total {
        if slot == drag.target {
            slots.push(drop_placeholder(cx));
            continue;
        }
        if let Some((display_index, application_index, layer)) = remaining.next() {
            slots.push(layer_card(
                this,
                design,
                layer,
                application_index,
                display_index,
                total - display_index,
                cx,
            ));
        }
    }
    slots
}

fn drop_placeholder(cx: &App) -> AnyElement {
    let surfaces = SurfaceLevels::current(cx);
    div()
        .debug_selector(|| "banner-drop-placeholder".into())
        .h(px(96.))
        .w_full()
        .flex_shrink_0()
        .rounded_lg()
        .border_2()
        .border_dashed()
        .border_color(cx.theme().primary)
        .bg(surfaces.accent_soft)
        .into_any_element()
}

fn layer_card(
    this: &BannerDesigner,
    design: &BannerDesign,
    layer: BannerLayer,
    application_index: usize,
    display_index: usize,
    order: usize,
    cx: &Context<'_, BannerDesigner>,
) -> AnyElement {
    let surfaces = SurfaceLevels::current(cx);
    let single = BannerDesign {
        base_color: design.base_color,
        layers: vec![layer],
    };
    h_flex()
        .id(("banner-layer", application_index))
        .h(px(96.))
        .flex_shrink_0()
        .items_center()
        .gap_2()
        .p_2()
        .rounded_lg()
        .border_1()
        .border_color(surfaces.border)
        .bg(surfaces.raised)
        .child(
            div()
                .id(("banner-grip", application_index))
                .flex()
                .items_center()
                .justify_center()
                .p(px(2.))
                .rounded_sm()
                .cursor(CursorStyle::OpenHand)
                .hover(move |style| style.bg(surfaces.overlay))
                .child(
                    Icon::new(DesignIcon::GripVertical)
                        .size(px(16.))
                        .text_color(cx.theme().muted_foreground),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        this.begin_layer_drag(display_index, event.position, window, cx)
                    }),
                ),
        )
        .child(framed_preview(&this.images, &single, 2, cx))
        .child(layer_text(design, layer, order, cx))
        .child(layer_actions(application_index, cx))
        .into_any_element()
}

fn layer_actions(application_index: usize, cx: &Context<'_, BannerDesigner>) -> Div {
    h_flex()
        .flex_shrink_0()
        .gap_1()
        .child(
            square_icon_button(
                ("banner-edit", application_index),
                DesignIcon::Pencil,
                tr(cx, "banner-designer.layer.edit"),
                false,
                cx,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.show_layer_editor(Some(application_index), window, cx)
            })),
        )
        .child(
            square_icon_button(
                ("banner-remove", application_index),
                DesignIcon::Trash,
                tr(cx, "banner-designer.layer.remove"),
                false,
                cx,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.remove_layer(application_index, cx))),
        )
}

fn layer_text(design: &BannerDesign, layer: BannerLayer, order: usize, cx: &App) -> Div {
    let surfaces = SurfaceLevels::current(cx);
    let pattern_name = tr(cx, super::names::pattern_key(layer.pattern));
    let color_name = tr(cx, super::names::color_key(layer.color));
    let _ = design;
    v_flex()
        .flex_1()
        .min_w_0()
        .gap_1()
        .child(
            h_flex()
                .gap(px(6.))
                .items_center()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(16.))
                        .flex_shrink_0()
                        .rounded_full()
                        .bg(surfaces.overlay)
                        .text_size(px(10.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().muted_foreground)
                        .child(order.to_string()),
                )
                .child(
                    div()
                        .truncate()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(pattern_name),
                ),
        )
        .child(
            h_flex()
                .gap(px(6.))
                .items_center()
                .child(color_swatch(layer.color, 12., cx))
                .child(
                    div()
                        .truncate()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(color_name),
                ),
        )
}

/// The floating copy of the dragged layer card that follows the pointer.
pub(super) fn ghost_card(
    this: &BannerDesigner,
    design: &BannerDesign,
    layer: BannerLayer,
    order: usize,
    width: f32,
    cx: &App,
) -> AnyElement {
    let surfaces = SurfaceLevels::current(cx);
    let single = BannerDesign {
        base_color: design.base_color,
        layers: vec![layer],
    };
    h_flex()
        .debug_selector(|| "banner-drag-ghost".into())
        .h(px(96.))
        .w(px(width))
        .items_center()
        .gap_2()
        .p_2()
        .rounded_lg()
        .border_1()
        .border_color(cx.theme().primary)
        .bg(surfaces.raised)
        .opacity(0.96)
        .shadow(surfaces.float_shadow(cx))
        .child(
            Icon::new(DesignIcon::GripVertical)
                .size(px(16.))
                .flex_shrink_0()
                .ml(px(2.))
                .text_color(cx.theme().muted_foreground),
        )
        .child(framed_preview(&this.images, &single, 2, cx))
        .child(layer_text(design, layer, order, cx))
        .child(
            h_flex()
                .flex_shrink_0()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(34.))
                        .child(
                            Icon::new(DesignIcon::Pencil)
                                .size(px(15.))
                                .text_color(cx.theme().muted_foreground),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(34.))
                        .child(
                            Icon::new(DesignIcon::Trash)
                                .size(px(15.))
                                .text_color(cx.theme().muted_foreground),
                        ),
                ),
        )
        .into_any_element()
}
