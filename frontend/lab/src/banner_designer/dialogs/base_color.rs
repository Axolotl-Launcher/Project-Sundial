// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Base color dialog: picking a dye applies it immediately.

use super::{cancel_button, close_after, dialog_closed};
use crate::banner_designer::widgets::color_grid;
use crate::banner_designer::{BannerDesigner, Dialog};
use crate::i18n::tr;
use axlauncher_core::desktop::banner_designer::DyeColor;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Context, DialogFooter, Div, WeakEntity, Window, div, open_quiet_dialog, px,
    v_flex,
};

impl BannerDesigner {
    pub(crate) fn show_base_color(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        show_base_color_dialog(self, window, cx);
    }
}

fn show_base_color_dialog(
    this: &mut BannerDesigner,
    window: &mut Window,
    cx: &mut Context<'_, BannerDesigner>,
) {
    this.dialog = Some(Dialog::BaseColor);
    this.base_color = this
        .design
        .as_ref()
        .map(|design| design.base_color)
        .unwrap_or(DyeColor::White);
    let view = cx.entity().downgrade();
    let closed = view.clone();
    open_quiet_dialog(window, cx, move |dialog, _, cx| {
        let closed = closed.clone();
        let Some(entity) = view.upgrade() else {
            return dialog;
        };
        let this = entity.read(cx);
        let close = cancel_button(
            "banner-base-close",
            "banner-designer.base-color.close",
            view.clone(),
            cx,
        );
        dialog
            .title(tr(cx, "banner-designer.base-color.title"))
            .w(px(544.))
            .child(base_color_body(this, view.clone(), cx))
            .footer(DialogFooter::new().child(close))
            .on_close(move |_, _, cx| dialog_closed(&closed, cx))
    });
}

fn base_color_body(this: &BannerDesigner, view: WeakEntity<BannerDesigner>, cx: &App) -> Div {
    v_flex()
        .gap_3()
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(tr(cx, "banner-designer.base-color.description")),
        )
        .child(color_grid(
            "banner-base-color",
            this.base_color,
            move |color, window, cx| apply_base_color(&view, color, window, cx),
            cx,
        ))
}

fn apply_base_color(
    view: &WeakEntity<BannerDesigner>,
    color: DyeColor,
    window: &mut Window,
    cx: &mut App,
) {
    close_after(view, window, cx, move |this, cx| {
        this.set_base_color(color, cx);
    });
}
