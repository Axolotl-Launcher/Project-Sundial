// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Keep the order in which the user opened the viewer, even while a scan completes.
use super::{Request, Screenshot, Screenshots};
use crate::i18n::tr;
use axlauncher_core::desktop::{
    events::DesktopEvents,
    instance_queries::{BrowseError, screenshots::Picture},
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Button, ClipboardItem, Context, DesignIcon, Disableable, Div, FocusHandle,
    Image, ImageFormat, KeyDownEvent, NotificationType, ObjectFit, Render, Task, Window, WindowExt,
    div, filled_icon_button, h_flex, img,
    library::{Tone, button},
    open_quiet_dialog, px, quiet_toast, square_icon_button, v_flex,
};
use std::{cell::Cell, sync::Arc};

enum ViewerRequest {
    Open(std::path::PathBuf),
    Recycle(Screenshot),
}

impl axlauncher_ui::EventEmitter<ViewerRequest> for Viewer {}

struct Viewer {
    events: DesktopEvents,
    items: Vec<Screenshot>,
    position: usize,
    instance: Option<String>,
    focus: FocusHandle,
    loading: Option<Task<()>>,
    image: Option<Arc<Image>>,
    dimensions: String,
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
                instance: self.instance.clone(),
                focus: cx.focus_handle(),
                loading: None,
                image: None,
                dimensions: String::new(),
                batch_blocked: self.batch_blocked(),
            };
            viewer.load(cx);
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
            ViewerRequest::Open(path) => cx.emit(Request::OpenInstance(path.clone())),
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
    fn load(&mut self, cx: &mut Context<'_, Self>) {
        let Some(shot) = self.items.get(self.position) else {
            return;
        };
        self.image = None;
        self.dimensions.clear();
        let reply = shot.load(&self.events);
        self.loading = Some(cx.spawn(async move |viewer, cx| {
            let result = reply.await;
            viewer
                .update(cx, |viewer, cx| viewer.loaded(result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error,"Screenshot preview closed"));
        }));
        cx.notify();
    }

    fn loaded(&mut self, result: Result<Picture, BrowseError>, cx: &mut Context<'_, Self>) {
        self.loading = None;
        match result {
            Ok(picture) => {
                self.dimensions = format!("{} × {}", picture.width, picture.height);
                self.image = Some(Arc::new(Image::from_bytes(ImageFormat::Png, picture.png)));
            }
            Err(error) => tracing::warn!(%error,"Could not preview screenshot"),
        }
        cx.notify();
    }

    fn step(&mut self, forward: bool, cx: &mut Context<'_, Self>) {
        let next = if forward {
            self.position.saturating_add(1)
        } else {
            self.position.saturating_sub(1)
        };
        if next != self.position && next < self.items.len() {
            self.position = next;
            self.load(cx);
        }
    }

    fn copy(&self, window: &mut Window, cx: &mut App) {
        let Some(image) = &self.image else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_image(image));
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
        if let Some(image) = self.image.clone() {
            return frame
                .debug_selector(|| "instance-shot-preview".into())
                .child(img(image).size_full().object_fit(ObjectFit::Contain));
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
                        .on_click(cx.listener(|viewer, _, _, cx| viewer.load(cx))),
                ),
        )
    }

    fn arrow(&self, forward: bool, cx: &Context<'_, Self>) -> Button {
        let (key, icon, disabled) = if forward {
            (
                "screenshots.next",
                DesignIcon::ChevronRight,
                self.position + 1 >= self.items.len(),
            )
        } else {
            (
                "screenshots.previous",
                DesignIcon::ChevronLeft,
                self.position == 0,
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

    fn details(&self, shot: &Screenshot, cx: &Context<'_, Self>) -> Div {
        let entry = shot
            .instances()
            .find(|entry| {
                self.instance
                    .as_ref()
                    .is_some_and(|key| entry.preference_key() == *key)
            })
            .unwrap_or_else(|| shot.instance());
        let directory = entry.location().directory().to_owned();
        let instance = button("screenshot-instance", Tone::Plain, cx)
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
                    .child(self.dimensions.clone()),
            )
            .child(instance)
    }

    fn tools(&self, shot: &Screenshot, cx: &Context<'_, Self>) -> Div {
        let copy = button("screenshot-copy", Tone::Normal, cx)
            .debug_selector(|| "screenshot-copy".into())
            .icon(DesignIcon::Copy)
            .label(tr(cx, "screenshots.copy"))
            .disabled(self.image.is_none())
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
        .disabled(self.batch_blocked)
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
            .child(copy)
            .child(reveal)
            .child(remove)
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
