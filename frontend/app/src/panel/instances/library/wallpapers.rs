// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! On-demand Minecraft wallpapers for the instance settings dialog.

use super::RootView;
use crate::i18n::{interpolate, tr};
use axlauncher_content_render::{ContentImages, ImageState};
use axlauncher_core::desktop::{
    content_catalog::{WALLPAPER_SITE, Wallpaper, WallpaperError, minecraft_wallpapers},
    instance_model::Instance,
    instance_queries::{InstanceArt, WallpaperCover, download_wallpaper, save_wallpaper},
};
use axlauncher_ui::kit::base::actions::Confirm;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Button, ClickEvent, Context, DesignIcon, Disableable, Div, ElementId,
    FontWeight, Icon, ObjectFit, Pixels, Role, ScrollableElement, Skeleton, SurfaceLevels, Task,
    WeakEntity, Window, WindowExt, div, h_flex, img,
    library::{self, Tone, button},
    open_quiet_dialog, px, skeleton_block, v_flex,
};
use futures::{FutureExt, channel::oneshot};
use std::rc::Rc;
use std::time::{Duration, Instant};

pub(super) struct Gallery {
    items: Vec<Wallpaper>,
    images: ContentImages,
    refreshed: Option<Instant>,
    status: Status,
}

enum Status {
    Idle,
    Loading,
    Downloading { title: String, _task: Task<()> },
    Failed(&'static str),
}

impl Gallery {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            items: Vec::new(),
            images: crate::project_content::renderer().images(cx),
            refreshed: None,
            status: Status::Idle,
        }
    }

    fn busy(&self) -> bool {
        matches!(self.status, Status::Loading | Status::Downloading { .. })
    }

    fn fresh(&self, now: Instant) -> bool {
        self.refreshed
            .is_some_and(|t| now.duration_since(t) < Duration::from_hours(24))
    }

    fn set<View: 'static>(&mut self, status: Status, cx: &mut Context<'_, View>) {
        self.status = status;
        cx.notify();
    }

    fn dismiss(&mut self) {
        if !matches!(self.status, Status::Loading) {
            self.status = Status::Idle;
        }
    }

    fn receive<View: 'static>(
        &mut self,
        result: Result<Vec<Wallpaper>, WallpaperError>,
        cx: &mut Context<'_, View>,
    ) {
        let Ok(items) = result else {
            return self.set(Status::Failed("wallpapers.failed"), cx);
        };
        self.items = items;
        self.images.clear(cx);
        self.refreshed = Some(Instant::now());
        self.set(Status::Idle, cx);
    }
}

fn dialog_width(window: &Window) -> Pixels {
    (window.viewport_size().width - px(48.)).min(px(800.))
}

impl RootView {
    pub(super) fn wallpaper_button(entry: Instance, cx: &Context<'_, Self>) -> Button {
        button("official-wallpapers", Tone::Normal, cx)
            .label(tr(cx, "wallpapers.title"))
            .debug_selector(|| "official-wallpapers".into())
            .on_click(cx.listener(move |view, _, window, cx| {
                view.open_wallpapers(entry.clone(), window, cx)
            }))
    }

    fn dismiss_wallpapers(root: &WeakEntity<Self>, cx: &mut App) {
        root.update(cx, |view, _| view.library.wallpapers.dismiss())
            .unwrap_or_else(|error| tracing::debug!(%error, "Wallpaper picker closed"));
    }

    fn open_wallpapers(
        &mut self,
        entry: Instance,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.library.wallpapers.fresh(Instant::now()) {
            self.refresh_wallpapers(cx);
        }
        let root = cx.weak_entity();
        open_quiet_dialog(window, cx, move |dialog, window, cx| {
            let body = root
                .update(cx, |v, cx| v.wallpaper_grid(&entry, window, cx))
                .unwrap_or_else(|_| div().child(tr(cx, "content-index.no-instance")));
            let root = root.clone();
            dialog
                .width(dialog_width(window))
                .title(tr(cx, "wallpapers.title"))
                .on_ok(|_, _, _| false)
                .on_close(move |_, _, cx| Self::dismiss_wallpapers(&root, cx))
                .child(body)
        });
    }

    fn wallpaper_grid(
        &self,
        entry: &Instance,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let entry = entry.clone();
        let choose = cx.listener(move |view, item: &Wallpaper, window, cx| {
            view.choose_wallpaper(entry.clone(), item.clone(), window, cx)
        });
        let refresh = cx.listener(|view, _, _, cx| view.refresh_wallpapers(cx));
        self.library.wallpapers.grid(window, cx, choose, refresh)
    }

    fn refresh_wallpapers(&mut self, cx: &mut Context<'_, Self>) {
        let gallery = &mut self.library.wallpapers;
        if gallery.busy() {
            return;
        }
        gallery.set(Status::Loading, cx);
        let runtime = self.events.runtime();
        let job = cx.background_spawn(async move { minecraft_wallpapers(&runtime) });
        cx.spawn(async move |view, cx| {
            let result = job.await;
            view.update(cx, |view, cx| view.library.wallpapers.receive(result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Wallpaper catalog closed"));
        })
        .detach();
    }

    fn choose_wallpaper(
        &mut self,
        entry: Instance,
        item: Wallpaper,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.library.wallpapers.busy() {
            return;
        }
        let title = item.title().to_owned();
        let runtime = self.events.runtime();
        let (active, cancel) = oneshot::channel::<()>();
        let job = cx
            .background_spawn(async move { download_wallpaper(&runtime, &item, cancel.map(drop)) });
        // Dismissing the picker drops the task and signals the HTTP request to stop.
        let task = cx.spawn_in(window, async move |view, cx| {
            let result = job.await;
            drop(active);
            view.update_in(cx, |v, w, cx| v.apply_wallpaper(entry, result, w, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Wallpaper picker closed"));
        });
        self.library
            .wallpapers
            .set(Status::Downloading { title, _task: task }, cx);
    }

    fn apply_wallpaper(
        &mut self,
        entry: Instance,
        result: Result<WallpaperCover, WallpaperError>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let cover = match result {
            Ok(cover) => cover,
            Err(error) => {
                let key = match error {
                    WallpaperError::Unavailable => "wallpapers.download-failed",
                    WallpaperError::InvalidResponse => "wallpapers.invalid",
                };
                return self.library.wallpapers.set(Status::Failed(key), cx);
            }
        };
        let directory = entry.location().directory();
        let target = self.instances.find(directory).filter(|current| {
            current.id() == entry.id() && !self.instance_folder_is_busy(directory)
        });
        let Some((data, current)) = self.paths.clone().zip(target) else {
            return self
                .library
                .wallpapers
                .set(Status::Failed("wallpapers.busy"), cx);
        };
        let Some(key) = self.library.art.begin_edit(current, InstanceArt::Cover) else {
            return self
                .library
                .wallpapers
                .set(Status::Failed("wallpapers.busy"), cx);
        };
        let save = save_wallpaper(&self.events, data, current.clone(), cover);
        self.library.wallpapers.set(Status::Idle, cx);
        window.close_dialog(cx);
        cx.spawn(async move |view, cx| {
            let result = save.await.map_err(|error| error.to_string());
            view.update(cx, |view, cx| view.finish_art(key, Some(result), cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Instance settings closed"));
        })
        .detach();
    }
}

impl Gallery {
    fn grid(
        &self,
        window: &mut Window,
        cx: &mut App,
        choose: impl Fn(&Wallpaper, &mut Window, &mut App) + 'static,
        refresh: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Div {
        let choose = Rc::new(choose);
        let width = dialog_width(window);
        let height = (window.viewport_size().height - px(240.)).clamp(px(124.), px(540.));
        let columns = grid_columns(width);
        let loading = matches!(self.status, Status::Loading);
        let side = (width - px(64.)) / f32::from(columns) - px(8.);
        let placeholders = (0..usize::from(columns) * 3).map(|slot| {
            div()
                .id(("wallpaper-placeholder", slot))
                .debug_selector(move || format!("wallpaper-placeholder:{slot}"))
                .h(side)
                .w_full()
                .min_w_0()
                .child(skeleton_block(cx).size_full().rounded_lg())
        });
        let mut grid = div()
            .grid()
            .grid_cols(columns)
            .gap_2()
            .w_full()
            .p_1()
            .pr_3()
            .when(loading && self.items.is_empty(), |grid| {
                grid.children(placeholders)
            });
        for item in &self.items {
            let image = self.images.load_state(Some(item.preview()), window, cx);
            let button = tile(item, image, side, cx).disabled(self.busy());
            let choose = choose.clone();
            let item = item.clone();
            let apply = move |window: &mut Window, cx: &mut App| choose(&item, window, cx);
            let confirm = apply.clone();
            // The dialog binds Enter to Confirm before a focused button receives a key press.
            grid = grid.child(
                button
                    .on_action(move |_: &Confirm, window, cx| confirm(window, cx))
                    .on_click(move |_, window, cx| apply(window, cx)),
            );
        }
        v_flex()
            .gap_2()
            .w_full()
            .child(self.wallpaper_tools(cx, refresh))
            .child(
                div()
                    .id("wallpapers-grid")
                    .debug_selector(|| "wallpapers-grid".into())
                    .when(loading, |grid| {
                        grid.role(Role::Status)
                            .aria_label(tr(cx, "wallpapers.loading"))
                    })
                    .h(height)
                    .overflow_y_scrollbar()
                    .child(grid),
            )
    }

    fn wallpaper_tools(
        &self,
        cx: &App,
        refresh: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Div {
        let notice = div()
            .text_sm()
            .flex_1()
            .min_w(px(150.))
            .text_color(cx.theme().muted_foreground);
        let notice = match &self.status {
            Status::Loading => notice,
            Status::Downloading { title, .. } => notice.child(interpolate(
                tr(cx, "wallpapers.downloading"),
                &[("title", title)],
            )),
            Status::Failed(key) => notice.text_color(cx.theme().danger).child(tr(cx, key)),
            Status::Idle => notice.child(tr(cx, "wallpapers.hint")),
        };
        let site = button("wallpaper-source", Tone::Plain, cx)
            .icon(DesignIcon::ArrowUpRight)
            .label("Minecraft.net")
            .on_click(|_, _, cx| cx.open_url(WALLPAPER_SITE));
        let refresh = library::icon_button(
            "wallpapers-refresh",
            DesignIcon::RefreshCw,
            tr(cx, "content-index.refresh"),
            cx,
        )
        .loading(matches!(self.status, Status::Loading))
        .disabled(self.busy())
        .on_click(refresh);
        h_flex()
            .flex_wrap()
            .gap_2()
            .child(notice)
            .child(h_flex().gap_1().child(site).child(refresh))
    }
}

fn grid_columns(width: Pixels) -> u16 {
    if width >= px(740.) {
        4
    } else if width >= px(560.) {
        3
    } else if width >= px(380.) {
        2
    } else {
        1
    }
}

fn tile(item: &Wallpaper, image: ImageState, side: Pixels, cx: &App) -> Button {
    let title = item.title().to_owned();
    let id = ElementId::Name(item.archive_name().to_owned().into());
    let levels = SurfaceLevels::current(cx);
    let mut frame = div()
        .relative()
        .flex()
        .size_full()
        .items_center()
        .justify_center()
        .bg(levels.raised)
        .rounded_lg()
        .overflow_hidden();
    frame = match image {
        ImageState::Ready(asset) => {
            let label = title.clone();
            frame
                .debug_selector(move || format!("wallpaper-image:{label}"))
                .child(img(asset).size_full().object_fit(ObjectFit::Cover))
        }
        ImageState::Loading => frame.child(Skeleton::new().size_full()),
        ImageState::Unavailable => frame.child(Icon::new(DesignIcon::Image)),
    };
    let label = title.clone();
    let caption = div()
        .absolute()
        .bottom_2()
        .right_2()
        .max_w(side - px(18.))
        .whitespace_normal()
        .text_right()
        .line_clamp(2)
        .text_ellipsis()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(library::banner_text())
        .debug_selector(move || format!("wallpaper-title:{label}"))
        .child(title.clone());
    button(id, Tone::Subtle, cx)
        .h(side)
        .w_full()
        .p_0()
        .rounded_lg()
        .min_w_0()
        .accessibility_label(title.clone())
        .debug_selector(move || format!("wallpaper:{title}"))
        .child(frame.child(library::banner_shade()).child(caption))
}

#[cfg(all(test, debug_assertions))]
#[path = "../../../../../../tests/frontend/app/src/panel/instances/library/wallpapers.rs"]
mod tests;
