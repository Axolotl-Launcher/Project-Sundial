// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Screenshot, Viewer, ViewerRequest, ZoomAction};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Button, Context, DesignIcon, Disableable, Div, div, filled_icon_button, h_flex,
    library::{Tone, button},
    px, square_icon_button,
};

impl Viewer {
    fn arrow(&self, forward: bool, cx: &Context<'_, Self>) -> Button {
        let (key, icon, disabled) = if forward {
            (
                "screenshots.next",
                DesignIcon::ChevronRight,
                self.target() + 1 >= self.items.len(),
            )
        } else {
            (
                "screenshots.previous",
                DesignIcon::ChevronLeft,
                self.target() == 0,
            )
        };
        filled_icon_button(key, icon, tr(cx, key), false, cx)
            .flex_shrink_0()
            .disabled(disabled)
            .debug_selector(move || key.into())
            .on_click(cx.listener(move |viewer, _, window, cx| {
                viewer.focus.focus(window, cx);
                viewer.step(forward, cx);
            }))
    }

    pub(super) fn details(&self, shot: &Screenshot, cx: &Context<'_, Self>) -> Div {
        let entry = shot.instance();
        let directory = entry.location().directory().to_owned();
        let instance = button("screenshot-instance", Tone::Plain, cx)
            .rounded_full()
            .debug_selector(|| "screenshot-instance".into())
            .icon(DesignIcon::Boxes)
            .label(entry.name().to_owned())
            .max_w(px(176.))
            .flex_shrink_1()
            .tooltip(entry.name().to_owned())
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(ViewerRequest::Open(directory.clone()));
            }));
        h_flex()
            .w_full()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .child(shot.name().to_owned()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .when(self.loading.is_some(), |status| {
                        status.child(tr(cx, "screenshots.loading"))
                    })
                    .when(self.loading.is_none(), |status| {
                        status.children(
                            self.preview
                                .as_ref()
                                .map(|preview| preview.dimensions.clone()),
                        )
                    }),
            )
            .child(instance)
    }

    fn zoom_tools(&self, cx: &Context<'_, Self>) -> Div {
        let control = |key, icon, action| {
            square_icon_button(key, icon, tr(cx, key), false, cx)
                .debug_selector(move || String::from(key))
                .disabled(self.preview.is_err())
                .on_click(cx.listener(move |view, _, _, cx| view.zoom(action, cx)))
        };
        h_flex()
            .flex_shrink_0()
            .gap_1()
            .child(control(
                "screenshots.zoom-out",
                DesignIcon::Minus,
                ZoomAction::Out,
            ))
            .child(control(
                "screenshots.fit",
                DesignIcon::Expand,
                ZoomAction::Fit,
            ))
            .child(control(
                "screenshots.zoom-in",
                DesignIcon::Plus,
                ZoomAction::In,
            ))
    }

    pub(super) fn tools(&self, shot: &Screenshot, cx: &Context<'_, Self>) -> Div {
        let copy = button("screenshot-copy", Tone::Normal, cx)
            .debug_selector(|| "screenshot-copy".into())
            .icon(DesignIcon::Copy)
            .label(tr(cx, "screenshots.copy"))
            .disabled(self.preview.is_err())
            .on_click(cx.listener(|viewer, _, window, cx| viewer.copy(window, cx)));
        let path = shot.path();
        let reveal = filled_icon_button(
            "reveal-shot",
            DesignIcon::FolderOpen,
            tr(cx, "content-index.reveal"),
            false,
            cx,
        )
        .debug_selector(|| "reveal-shot".into())
        .flex_shrink_0()
        .on_click(move |_, _, cx| cx.reveal_path(&path));
        let shot = shot.clone();
        let remove = square_icon_button(
            "screenshot-recycle",
            DesignIcon::Trash,
            tr(cx, "screenshots.recycle"),
            false,
            cx,
        )
        .debug_selector(|| "screenshot-recycle".into())
        .flex_shrink_0()
        .disabled(self.batch_blocked || self.loading.is_some())
        .on_click(cx.listener(move |_, _, _, cx| {
            cx.emit(ViewerRequest::Recycle(shot.clone()));
        }));
        h_flex()
            .w_full()
            .gap_2()
            .child(self.arrow(false, cx))
            .child(
                div()
                    .text_sm()
                    .child(format!("{} / {}", self.position + 1, self.items.len())),
            )
            .child(self.arrow(true, cx))
            .child(div().flex_1())
            .child(self.zoom_tools(cx))
            .child(div().flex_1())
            .child(copy)
            .child(reveal)
            .child(remove)
    }
}
