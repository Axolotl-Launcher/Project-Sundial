// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Base color dialog: picking a dye applies it immediately.

use crate::banner_designer::widgets::color_grid;
use crate::banner_designer::{BannerDesigner, Dialog};
use crate::i18n::tr;
use axlauncher_core::desktop::banner_designer::DyeColor;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Context, DialogFooter, Div, QuietDialog, WeakEntity, Window, div,
    open_quiet_dialog, px, v_flex,
};

impl BannerDesigner {
    pub(crate) fn show_base_color(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        BannerDesigner::show_base_color_dialog(self, window, cx);
    }

    fn show_base_color_dialog(this: &mut Self, window: &mut Window, cx: &mut Context<'_, Self>) {
        this.dialog = Some(Dialog::BaseColor);
        this.base_color = this
            .design
            .as_ref()
            .map(|design| design.base_color)
            .unwrap_or(DyeColor::White);
        let view = cx.entity().downgrade();
        let closed = view.clone();
        open_quiet_dialog(window, cx, move |dialog, _, cx| {
            Self::build_base_color_dialog(dialog, &view, &closed, cx)
        });
    }

    fn build_base_color_dialog(
        dialog: QuietDialog,
        view: &WeakEntity<Self>,
        closed: &WeakEntity<Self>,
        cx: &mut App,
    ) -> QuietDialog {
        let Some(entity) = view.upgrade() else {
            return dialog;
        };
        let closed = closed.clone();
        let this = entity.read(cx);
        let close = Self::cancel_button(
            "banner-base-close",
            "banner-designer.base-color.close",
            view.clone(),
            cx,
        );
        dialog
            .title(tr(cx, "banner-designer.base-color.title"))
            .w(px(544.))
            .child(Self::base_color_body(this, view.clone(), cx))
            .footer(DialogFooter::new().child(close))
            .on_close(move |_, _, cx| Self::close_dialog_view(&closed, cx))
    }
}

impl BannerDesigner {
    fn base_color_body(this: &Self, view: WeakEntity<Self>, cx: &App) -> Div {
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
                &this.items,
                true,
                move |color, window, cx| BannerDesigner::apply_base_color(&view, color, window, cx),
                cx,
            ))
    }
}

impl BannerDesigner {
    fn apply_base_color(
        view: &WeakEntity<Self>,
        color: DyeColor,
        window: &mut Window,
        cx: &mut App,
    ) {
        BannerDesigner::close_after(view, window, cx, move |this, cx| {
            this.set_base_color(color, cx);
        });
    }
}
