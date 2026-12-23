// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Keep the order in which the user opened the viewer, even while a scan completes.
mod controls;

use super::{OpenInstance, Screenshot, Screenshots};
use crate::i18n::tr;
use axlauncher_content_render::{ImageViewer, ZoomAction};
use axlauncher_core::desktop::events::DesktopEvents;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, ClipboardItem, Context, Div, Entity, FocusHandle, Image, ImageFormat,
    KeyDownEvent, NotificationType, Render, RenderImage, Task, Window, WindowExt, div, h_flex,
    library::{Tone, button},
    motion, open_quiet_dialog, px, quiet_toast, v_flex,
};
use std::{cell::Cell, sync::Arc};

enum ViewerRequest {
    Open(std::path::PathBuf),
    Recycle(Screenshot),
}

impl axlauncher_ui::EventEmitter<ViewerRequest> for Viewer {}

struct Preview {
    image: Arc<Image>,
    canvas: Entity<ImageViewer>,
    dimensions: String,
}

struct Viewer {
    events: DesktopEvents,
    items: Vec<Screenshot>,
    position: usize,
    focus: FocusHandle,
    loading: Option<(usize, Task<()>)>,
    preview: Option<Preview>,
    batch_blocked: bool,
}

impl Screenshots {
    pub(super) fn view_screenshot(
        &self,
        position: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let visible: Vec<_> = self.timeline.expanded(self.visible.len()).collect();
        let Some(position) = visible.iter().position(|i| *i == position) else {
            return;
        };
        let items = visible
            .into_iter()
            .filter_map(|i| self.at(i).cloned())
            .collect();
        let gallery = cx.entity();
        let viewer = cx.new(|cx| {
            cx.observe(&gallery, Self::sync_viewer).detach();
            let mut viewer = Viewer {
                items,
                position,
                events: self.events.clone(),
                focus: cx.focus_handle(),
                loading: None,
                preview: None,
                batch_blocked: self.batch_blocked(),
            };
            viewer.load(position, cx);
            viewer
        });
        cx.subscribe_in(&viewer, window, Self::viewer_request)
            .detach();
        open_viewer(viewer, window, cx);
    }

    fn sync_viewer(
        viewer: &mut Viewer,
        gallery: axlauncher_ui::Entity<Self>,
        cx: &mut Context<'_, Viewer>,
    ) {
        viewer.batch_blocked = gallery.read(cx).batch_blocked();
        cx.notify();
    }

    fn viewer_request(
        &mut self,
        _: &axlauncher_ui::Entity<Viewer>,
        request: &ViewerRequest,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(request, ViewerRequest::Recycle(_)) && self.reject_busy(window, cx) {
            return;
        }
        // The subscription holds a weak viewer. Keep the dialog alive through delivery.
        window.close_dialog(cx);
        match request {
            ViewerRequest::Open(path) => cx.emit(OpenInstance(path.clone())),
            ViewerRequest::Recycle(shot) => {
                Self::confirm_recycle(vec![shot.clone()], cx.weak_entity(), window, cx)
            }
        }
    }
}

fn open_viewer(viewer: axlauncher_ui::Entity<Viewer>, window: &mut Window, cx: &mut App) {
    let first = Cell::new(true);
    open_quiet_dialog(window, cx, move |dialog, window, cx| {
        if first.replace(false) {
            let focus = viewer.read(cx).focus.clone();
            focus.focus(window, cx);
        }
        dialog
            .width((window.viewport_size().width - px(72.)).min(px(1280.)))
            .title(tr(cx, "navigation.screenshots"))
            .child(viewer.clone())
    });
}

impl Viewer {
    fn load(&mut self, position: usize, cx: &mut Context<'_, Self>) {
        let shot = &self.items[position];
        let reply = shot.load(&self.events);
        let renderer = cx.svg_renderer();
        // Start motion only when GPUI can paint the destination at full resolution.
        let decoded = cx.background_spawn(async move {
            let picture = reply.await?;
            let image = Arc::new(Image::from_bytes(ImageFormat::Png, picture.png));
            let rendered = image.to_image_data(renderer)?;
            Ok((image, rendered))
        });
        let task = cx.spawn(async move |viewer, cx| {
            let result = decoded.await;
            viewer
                .update(cx, |viewer, cx| viewer.loaded(position, result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error,"Screenshot preview closed"));
        });
        self.loading = Some((position, task));
        cx.notify();
    }

    fn loaded(
        &mut self,
        position: usize,
        result: axlauncher_ui::Result<(Arc<Image>, Arc<RenderImage>)>,
        cx: &mut Context<'_, Self>,
    ) {
        self.loading = None;
        self.position = position;
        self.preview = match result {
            Ok((image, rendered)) => {
                let size = rendered.size(0);
                let name = self.items[position].name().to_owned();
                Some(Preview {
                    canvas: cx.new(|cx| ImageViewer::embedded(rendered, name.into(), cx)),
                    image,
                    dimensions: format!("{} × {}", i32::from(size.width), i32::from(size.height)),
                })
            }
            Err(error) => {
                tracing::warn!(%error,"Could not preview screenshot");
                None
            }
        };
        cx.notify();
    }

    fn target(&self) -> usize {
        self.loading
            .as_ref()
            .map_or(self.position, |(position, _)| *position)
    }

    fn step(&mut self, forward: bool, cx: &mut Context<'_, Self>) {
        let target = self.target();
        let next = if forward {
            target.saturating_add(1)
        } else {
            target.saturating_sub(1)
        };
        if next == target || next >= self.items.len() {
            return;
        }
        if next == self.position && self.preview.is_some() {
            self.loading = None;
            cx.notify();
            return;
        }
        self.load(next, cx);
    }

    fn copy(&self, window: &mut Window, cx: &mut App) {
        let Some(preview) = &self.preview else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_image(&preview.image));
        window.push_notification(
            quiet_toast(NotificationType::Success, tr(cx, "screenshots.copied"), cx),
            cx,
        );
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        let modifiers = event.keystroke.modifiers;
        match event.keystroke.key.as_str() {
            "left" => self.step(false, cx),
            "right" => self.step(true, cx),
            "+" | "=" => self.zoom(ZoomAction::In, cx),
            "-" => self.zoom(ZoomAction::Out, cx),
            "0" => self.zoom(ZoomAction::Fit, cx),
            "c" if modifiers.control || modifiers.platform => self.copy(window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn canvas(&self, window: &Window, cx: &mut Context<'_, Self>) -> Div {
        let frame = h_flex()
            .justify_center()
            .w_full()
            .h((window.viewport_size().height - px(266.)).max(px(100.)))
            .bg(cx.theme().background)
            .rounded_lg()
            .overflow_hidden();
        if let Some(preview) = &self.preview {
            return frame
                .debug_selector(|| "instance-shot-preview".into())
                .child(motion::slide_section(
                    div()
                        .size_full()
                        .debug_selector(|| format!("shot-preview-{}", self.position))
                        .child(preview.canvas.clone()),
                    "screenshot-slide",
                    self.position,
                ));
        }
        if self.loading.is_some() {
            return frame.child(tr(cx, "screenshots.loading"));
        }
        frame.debug_selector(|| "screenshot-broken".into()).child(
            v_flex()
                .items_center()
                .gap_3()
                .text_sm()
                .child(tr(cx, "screenshots.broken"))
                .child(
                    button("screenshot-retry", Tone::Normal, cx)
                        .label(tr(cx, "content-index.refresh"))
                        .on_click(cx.listener(|viewer, _, _, cx| viewer.load(viewer.position, cx))),
                ),
        )
    }

    fn zoom(&self, action: ZoomAction, cx: &mut App) {
        if let Some(preview) = &self.preview {
            preview
                .canvas
                .update(cx, |image, cx| image.zoom(action, cx));
        }
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let Some(shot) = self.items.get(self.position) else {
            return v_flex();
        };
        v_flex()
            .w_full()
            .gap_2()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(self.details(shot, cx))
            .child(self.canvas(window, cx))
            .child(self.tools(shot, cx))
    }
}
