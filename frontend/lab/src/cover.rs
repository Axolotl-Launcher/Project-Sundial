// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Each page owns its cover until the last frame using it is gone.
use axlauncher_ui::{
    App, AppContext, Context, Entity, IntoElement, Render, RenderImage, Task, Window,
    defer_drop_image, div, img, prelude::*,
};
use std::sync::Arc;

pub(crate) struct Cover {
    image: Option<Arc<RenderImage>>,
    _load: Task<()>,
}

impl Cover {
    pub(crate) fn load(bytes: &'static [u8], cx: &mut App) -> Entity<Self> {
        cx.new(|cx| Self::new(bytes, cx))
    }

    fn new(bytes: &'static [u8], cx: &mut Context<'_, Self>) -> Self {
        cx.on_release(|cover, cx| cover.release(cx)).detach();
        let pixels = cx.background_spawn(async move { decode(bytes) });
        let load = cx.spawn(async move |cover, cx| {
            let image = pixels.await;
            cover
                .update(cx, |cover, cx| cover.ready(image, cx))
                .unwrap_or_else(|error| tracing::debug!(%error,"Lab cover closed"));
        });
        Self {
            image: None,
            _load: load,
        }
    }

    fn ready(&mut self, image: Option<Arc<RenderImage>>, cx: &mut Context<'_, Self>) {
        self.image = image;
        cx.notify();
    }

    fn release(&mut self, cx: &mut App) {
        if let Some(image) = self.image.take() {
            defer_drop_image(image, cx);
        }
    }
}

impl Render for Cover {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .size_full()
            .children(self.image.clone().map(|image| img(image).size_full()))
    }
}

fn decode(bytes: &[u8]) -> Option<Arc<RenderImage>> {
    let decoded = image::load_from_memory(bytes)
        .inspect_err(|error| tracing::warn!(%error, "Could not decode the tool cover"))
        .ok()?;
    let mut pixels = decoded.into_rgba8();
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])))
}

#[cfg(test)]
#[path = "../../../tests/frontend/lab/src/cover.rs"]
mod tests;
