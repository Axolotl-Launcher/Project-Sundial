// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_content_render::ContentImages;
use axlauncher_core::desktop::downloads::{DownloadTaskKind, TASK_ICON_LIMIT, TaskSnapshot};
use axlauncher_ui::kit::base::ElementExt as _;
use axlauncher_ui::motion::image_reveal;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Div, Img, ObjectFit, SurfaceLevels, Window, cover_fallback_background, div,
    h_flex, img, linear_color_stop, linear_gradient, px,
};

pub(super) const INNER_RADIUS: axlauncher_ui::Pixels = px(17.);

pub(in crate::panel) type InstanceArt =
    dyn Fn(&std::path::Path, bool, bool, &App) -> Option<InstanceHeader>;

pub(in crate::panel) struct InstanceHeader {
    pub(in crate::panel) name: String,
    pub(in crate::panel) cover: Option<Div>,
    pub(in crate::panel) icon: Option<Div>,
    pub(in crate::panel) ready: bool,
}

pub(super) struct Artwork {
    images: ContentImages,
    viewport: u64,
    instance: Box<InstanceArt>,
}

impl Artwork {
    pub(super) fn new(instance: Box<InstanceArt>, cx: &mut App) -> Self {
        Self {
            viewport: 0,
            images: crate::project_content::renderer().download_images(cx),
            instance,
        }
    }

    pub(super) fn suspend(&mut self, cx: &mut App) {
        self.viewport = self.viewport.wrapping_add(1);
        self.images.suspend(cx);
    }

    pub(super) fn clear(&self, cx: &mut App) {
        self.images.clear(cx);
    }
}

#[derive(Default)]
pub(super) struct HeaderArt {
    visible: Option<axlauncher_ui::Entity<bool>>,
    pub(super) target: Option<String>,
    background: Option<Div>,
    icons: Vec<Div>,
}

impl Artwork {
    pub(super) fn load(
        &self,
        task: &TaskSnapshot,
        expansion: f32,
        window: &mut Window,
        cx: &mut App,
    ) -> HeaderArt {
        let art = task.artwork();
        let key = axlauncher_ui::SharedString::from(format!("{}-{}", task.id(), self.viewport));
        let id = axlauncher_ui::ElementId::Name(key.clone());
        let visible = window.use_keyed_state((id.clone(), "download-art"), cx, |_, _| false);
        let mut result = HeaderArt {
            visible: Some(visible.clone()),
            ..HeaderArt::default()
        };
        if !*visible.read(cx) {
            return result;
        }
        if let Some(directory) = &art.instance
            && let Some(InstanceHeader {
                name,
                cover,
                icon,
                ready,
            }) = (self.instance)(
                directory,
                matches!(
                    task.kind(),
                    DownloadTaskKind::ModpackUpgrade | DownloadTaskKind::Modpack
                ),
                expansion > 0.,
                cx,
            )
        {
            let amount = image_reveal((id, "instance"), ready, window, cx);
            result.target = Some(name);
            result.background = cover.map(|image| image.opacity(amount));
            result.icons.extend(icon);
        }
        if result.target.is_some() && task.kind() == DownloadTaskKind::Modpack {
            return result;
        }
        self.load_remote(task, expansion, &mut result, &key, window, cx);
        result.load_local(task, key, window, cx);
        result
    }

    fn load_remote(
        &self,
        task: &TaskSnapshot,
        expansion: f32,
        result: &mut HeaderArt,
        key: &axlauncher_ui::SharedString,
        window: &mut Window,
        cx: &mut App,
    ) {
        let images = &self.images;
        let art = task.artwork();
        let id = axlauncher_ui::ElementId::Name(key.clone());
        let mut first = None;
        for (slot, url) in art.icons.iter().take(TASK_ICON_LIMIT).enumerate() {
            let image = images.load(url, window, cx);
            let opacity = image_reveal((key.clone(), slot), image.is_some(), window, cx);
            first = first.or_else(|| image.clone());
            result
                .icons
                .extend(image.map(|image| badge(img(image), cx).opacity(opacity)));
        }
        if expansion <= 0. || task.kind() != DownloadTaskKind::Modpack || art.instance.is_some() {
            return;
        }
        let cover = art
            .cover
            .as_deref()
            .and_then(|url| images.load(url, window, cx));
        let shown = image_reveal((id.clone(), "showcase"), cover.is_some(), window, cx);
        if shown < 1.
            && let Some(icon) = first.as_ref()
        {
            let blur = images.blurred_backdrop(icon, cover_fallback_background(cx), window, cx);
            let opacity = image_reveal((id, "blur"), blur.is_some(), window, cx);
            result.background = blur.map(|pixels| background(img(pixels), cx).opacity(opacity));
        }
        if let Some(image) = cover {
            let layer = background(img(image), cx).opacity(shown);
            result.background = Some(match result.background.take() {
                Some(base) => div()
                    .absolute()
                    .inset_0()
                    .size_full()
                    .child(base)
                    .child(layer),
                None => layer,
            });
        }
    }
}

impl HeaderArt {
    fn load_local(
        &mut self,
        task: &TaskSnapshot,
        key: axlauncher_ui::SharedString,
        window: &mut Window,
        cx: &mut App,
    ) {
        let art = task.artwork();
        for (slot, path) in art
            .local_icons
            .iter()
            .enumerate()
            .take(TASK_ICON_LIMIT.saturating_sub(self.icons.len()))
        {
            let image = local_image(path.clone(), window, cx);
            let opacity = image_reveal(
                (key.clone(), TASK_ICON_LIMIT + slot),
                image.is_some(),
                window,
                cx,
            );
            self.icons
                .extend(image.map(|image| badge(img(image), cx).opacity(opacity)));
        }
    }

    pub(super) fn banner(
        &mut self,
        content: Div,
        collapsed: bool,
        expansion: f32,
        cx: &App,
    ) -> Div {
        let surface = SurfaceLevels::current(cx).card;
        let veil = if cx.theme().is_dark() { 0.38 } else { 0.52 };
        let gradient = |angle| {
            div()
                .absolute()
                .inset_0()
                .rounded_t(INNER_RADIUS)
                .bg(linear_gradient(
                    angle,
                    linear_color_stop(surface.opacity(0.87), 0.),
                    linear_color_stop(surface.opacity(0.), 0.48),
                ))
        };
        let header = div()
            .relative()
            .rounded_t(INNER_RADIUS)
            .when(collapsed, |layer| layer.rounded_b(INNER_RADIUS))
            .debug_selector(|| "download-header".into())
            .bg(surface)
            .when_some(
                self.background.take().filter(|_| expansion > 0.),
                |header, image| {
                    header
                        .child(image)
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .rounded_t(INNER_RADIUS)
                                .when(collapsed, |layer| layer.rounded_b(INNER_RADIUS))
                                .bg(surface.opacity(1. - (1. - veil) * expansion)),
                        )
                        .children([90., 270.].map(gradient))
                },
            )
            .child(content.relative());
        let Some(visible) = self.visible.take() else {
            return header;
        };
        header.on_prepaint(move |bounds, window, cx| {
            let shown = bounds.intersects(&window.content_mask().bounds);
            update_visibility(&visible, shown, cx);
        })
    }

    pub(super) fn stack(&mut self, fallback: Div) -> Div {
        if self.icons.is_empty() {
            return fallback;
        }
        h_flex().flex_shrink_0().children(
            self.icons
                .drain(..)
                .take(TASK_ICON_LIMIT)
                .enumerate()
                .map(|(index, icon)| icon.when(index > 0, |icon| icon.ml(px(-22.)))),
        )
    }
}

pub(in crate::panel) fn background(image: Img, cx: &App) -> Div {
    axlauncher_ui::gallery_cover(cx)
        .absolute()
        .inset_0()
        .size_full()
        .rounded_t(INNER_RADIUS)
        .child(
            image
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .min_w_full()
                .max_w_full()
                .min_h_full()
                .max_h_full()
                .object_fit(ObjectFit::Cover)
                .rounded_t(INNER_RADIUS)
                .debug_selector(|| "download-header-image".into()),
        )
}

fn update_visibility(visible: &axlauncher_ui::Entity<bool>, shown: bool, cx: &mut App) {
    if shown == *visible.read(cx) {
        return;
    }
    visible.update(cx, |state, cx| {
        *state = shown;
        cx.notify();
    });
}

fn local_image(
    path: std::path::PathBuf,
    window: &mut Window,
    cx: &mut App,
) -> Option<std::sync::Arc<axlauncher_ui::RenderImage>> {
    let axlauncher_ui::ImageSource::Resource(resource) = path.into() else {
        return None;
    };
    window
        .use_asset::<axlauncher_ui::ImgResourceLoader>(&resource, cx)
        .and_then(Result::ok)
}

fn badge(image: Img, cx: &App) -> Div {
    axlauncher_ui::card_art(cx)
        .bg(SurfaceLevels::current(cx).raised)
        .child(
            image
                .size_full()
                .rounded(px(12.))
                .object_fit(ObjectFit::Contain),
        )
}

const SWEEP_WIDTH: f32 = 0.62;
const SWEEP_OPACITY: f32 = 0.13;
const SWEEP_DURATION: std::time::Duration = std::time::Duration::from_millis(1800);

pub(super) fn sweep_phase(window: &mut Window, cx: &mut App) -> Option<f32> {
    if axlauncher_ui::mode::reduced_motion(cx) {
        return None;
    }
    let now = cx.background_executor().now();
    let start = window.use_keyed_state("download-sweep-clock", cx, move |_, _| now);
    window.request_animation_frame();
    let elapsed = now.saturating_duration_since(*start.read(cx));
    Some((elapsed.as_secs_f64() / SWEEP_DURATION.as_secs_f64()).fract() as f32)
}

pub(super) fn sweep(last: bool, phase: f32, cx: &App) -> impl IntoElement + use<> {
    use axlauncher_ui::relative;
    let front = phase * (1. + SWEEP_WIDTH);
    let start = (front - SWEEP_WIDTH).max(0.);
    let end = front.min(1.);
    let pink = cx.theme().primary;
    div()
        .absolute()
        .top_0()
        .h_full()
        .debug_selector(|| "download-sweep".into())
        .bg(linear_gradient(
            90.,
            linear_color_stop(pink.opacity(0.), 0.),
            linear_color_stop(pink.opacity(SWEEP_OPACITY), 1.),
        ))
        .left(relative(start))
        .w(relative((end - start).max(0.)))
        .when(last && start == 0., |bar| bar.rounded_bl(INNER_RADIUS))
        .when(last && end >= 1., |bar| bar.rounded_br(INNER_RADIUS))
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/downloads/artwork.rs"]
mod tests;
