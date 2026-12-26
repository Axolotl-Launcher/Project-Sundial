// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Page frame: header actions, the large preview and the sidebar.

use super::BannerDesigner;
use super::widgets;
use crate::i18n::tr;
use axlauncher_core::desktop::banner_designer::BannerDesign;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, Context, CursorStyle, DesignIcon, Disableable, Div, MouseButton, PageLayout,
    Render, SurfaceLevels, Window, canvas, div, h_flex, px, square_icon_button, v_flex,
};

/// Integer texel scale that fits the preview area of the current window.
fn preview_scale(window: &Window, layout: PageLayout) -> u32 {
    let height = f32::from(window.viewport_size().height) - 200.;
    let width = f32::from(layout.content_width()) - 400.;
    let by_height = (height / 40.).floor();
    let by_width = (width / 20.).floor();
    by_height.min(by_width).clamp(4., 12.) as u32
}

impl BannerDesigner {
    fn toolbar(&self, cx: &Context<'_, Self>) -> Div {
        let mut row = h_flex().justify_end().gap_2();
        if self.design.is_some() {
            row = row
                .child(
                    square_icon_button(
                        "banner-undo",
                        DesignIcon::Undo,
                        tr(cx, "banner-designer.undo"),
                        false,
                        cx,
                    )
                    .disabled(!self.history.can_undo())
                    .on_click(cx.listener(|this, _, _, cx| this.undo(cx))),
                )
                .child(
                    square_icon_button(
                        "banner-redo",
                        DesignIcon::Redo,
                        tr(cx, "banner-designer.redo"),
                        false,
                        cx,
                    )
                    .disabled(!self.history.can_redo())
                    .on_click(cx.listener(|this, _, _, cx| this.redo(cx))),
                );
        }
        row
    }

    fn editor(
        &self,
        layout: PageLayout,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let Some(design) = &self.design else {
            return div().into_any_element();
        };
        let surfaces = SurfaceLevels::current(cx);
        let scale = preview_scale(window, layout);
        let available = f32::from(layout.content_width());
        let width = (available * 0.32)
            .clamp(300., 352.)
            .min((available - 240.).max(260.));
        let preview = div()
            .debug_selector(|| "banner-preview".into())
            .flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .items_center()
            .justify_center()
            .p_6()
            .child(
                div()
                    .rounded(px(2.))
                    .shadow(surfaces.float_shadow(cx))
                    .child(widgets::banner_preview(&self.images, design, scale, cx)),
            );
        let stage_bounds = self.stage_bounds.clone();
        let stage_probe = canvas(move |area, _, _| stage_bounds.set(area), |_, (), _, _| {})
            .absolute()
            .size_full();
        let ghost = self.drag_ghost(design, width, cx);
        let body = h_flex()
            .flex_1()
            .min_h_0()
            .gap_3()
            .px(layout.inset())
            .pb_4()
            .child(preview)
            .child(self.sidebar(design, width, cx));
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .when(self.drag.is_some(), |stage| {
                stage.cursor(CursorStyle::ClosedHand)
            })
            .on_mouse_move(cx.listener(Self::drag_layer))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.end_layer_drag(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.end_layer_drag(cx)),
            )
            .child(stage_probe)
            .child(body)
            .when_some(ghost, |stage, ghost| stage.child(ghost))
            .into_any_element()
    }

    fn drag_ghost(
        &self,
        design: &BannerDesign,
        sidebar_width: f32,
        cx: &App,
    ) -> Option<AnyElement> {
        let drag = self.drag?;
        let layer = design.layers.iter().rev().nth(drag.from)?;
        let order = design.layers.len() - drag.from;
        let stage = self.stage_bounds.get();
        let left = drag.pointer.x - stage.origin.x - drag.offset.x;
        let top = drag.pointer.y - stage.origin.y - drag.offset.y;
        let width = (sidebar_width - 26.).max(120.);
        Some(
            div()
                .absolute()
                .left(left)
                .top(top)
                .child(BannerDesigner::ghost_card(
                    self, design, *layer, order, width, cx,
                ))
                .into_any_element(),
        )
    }
}

impl Render for BannerDesigner {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let layout = PageLayout::new(window);
        let mut page = v_flex()
            .id("banner-designer")
            .debug_selector(|| "banner-designer".into())
            .size_full()
            .min_h_0()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .child(layout.header(tr(cx, "banner-designer.title"), self.toolbar(cx), cx));
        if self.design.is_some() {
            page = page.child(self.editor(layout, window, cx));
        } else {
            page = page.child(self.start(layout, cx));
        }
        page
    }
}
