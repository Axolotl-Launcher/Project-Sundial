// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{BrowserItem, DesktopEvents};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Context, DesignIcon, ObjectFit, Render, RenderImage, Task, Window,
    defer_drop_image, div, h_flex, img,
    library::{Tone, button},
    open_quiet_dialog, px,
};
use std::sync::Arc;

pub(super) fn open(item: &BrowserItem, events: &DesktopEvents, window: &mut Window, cx: &mut App) {
    let path = item.path();
    let name = item.name().to_owned();
    let preview = cx.new(|cx| Preview::new(item, events, cx));
    open_quiet_dialog(window, cx, move |dialog, window, cx| {
        let reveal = path.clone();
        dialog
            .width((window.viewport_size().width - px(72.)).min(px(1280.)))
            .title(name.clone())
            .child(preview.clone())
            .child(
                h_flex().justify_end().child(
                    button("reveal-shot", Tone::Normal, cx)
                        .icon(DesignIcon::FolderOpen)
                        .label(tr(cx, "content-index.reveal"))
                        .on_click(move |_, _, cx| cx.reveal_path(&reveal)),
                ),
            )
    });
}

struct Preview {
    loading: Option<Task<()>>,
    image: Result<Arc<RenderImage>, &'static str>,
}

impl Preview {
    fn new(item: &BrowserItem, events: &DesktopEvents, cx: &mut Context<'_, Self>) -> Self {
        cx.on_release(|preview, cx| {
            if let Ok(image) = &preview.image {
                defer_drop_image(image.clone(), cx);
            }
        })
        .detach();
        let reply = item.screenshot_preview(events);
        let decoded = crate::panel::instances::screenshot_images::decode_png(
            async move { Ok(reply.await?.png) },
            cx,
        );
        let task = cx.spawn(async move |view, cx| {
            let result = decoded.await;
            view.update(cx, |view, cx| {
                view.loading = None;
                view.image = result.map(|(_, rendered)| rendered);
                cx.notify();
            })
            .unwrap_or_else(|error| tracing::debug!(%error, "Screenshot preview closed"));
        });
        Self {
            loading: Some(task),
            image: Err("screenshots.loading"),
        }
    }
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let frame = div()
            .w_full()
            .h((window.viewport_size().height - px(220.)).max(px(100.)))
            .bg(cx.theme().background)
            .rounded_lg()
            .overflow_hidden();
        match &self.image {
            Ok(image) => frame
                .debug_selector(|| "instance-shot-preview".into())
                .child(
                    img(image.clone())
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                ),
            Err(_) if self.loading.is_some() => frame.child(tr(cx, "screenshots.loading")),
            Err(key) => frame
                .debug_selector(|| "screenshot-broken".into())
                .child(tr(cx, key)),
        }
    }
}
