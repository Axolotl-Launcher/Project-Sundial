// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Gallery indices stay stable until a new scan drops the cache and its tasks.
use crate::i18n::tr;
use axlauncher_core::desktop::instance_queries::{BrowseError, screenshots::Picture};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, Context, Entity, Image, ImageFormat, ObjectFit, Pixels, RenderImage, Task,
    defer_drop_image, div, img,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

pub(in crate::panel::instances) type Decoded = Result<(Arc<Image>, Arc<RenderImage>), &'static str>;

pub(in crate::panel::instances) fn decode_preview(
    reply: impl Future<Output = Result<Picture, BrowseError>> + Send + 'static,
    cx: &App,
) -> Task<Decoded> {
    decode_png(async move { Ok(reply.await?.png) }, Purpose::Preview, cx)
}

enum Purpose {
    Preview,
    Thumbnail,
}

impl Purpose {
    fn report(&self, error: &dyn std::fmt::Display) {
        match self {
            Self::Preview => tracing::warn!(%error, "Could not preview screenshot"),
            Self::Thumbnail => tracing::debug!(%error, "Screenshot thumbnail unavailable"),
        }
    }
}

// RenderImage bypasses GPUI's application-wide path and encoded-image asset caches.
fn decode_png(
    reply: impl Future<Output = Result<Vec<u8>, BrowseError>> + Send + 'static,
    purpose: Purpose,
    cx: &App,
) -> Task<Decoded> {
    let renderer = cx.svg_renderer();
    cx.background_spawn(async move {
        let bytes = reply.await.map_err(|error| {
            purpose.report(&error);
            match error {
                BrowseError::Io(error) if error.kind() == std::io::ErrorKind::FileTooLarge => {
                    "screenshots.too-large"
                }
                _ => "screenshots.broken",
            }
        })?;
        let image = Arc::new(Image::from_bytes(ImageFormat::Png, bytes));
        let rendered = image.to_image_data(renderer).map_err(|error| {
            purpose.report(&error);
            "screenshots.broken"
        })?;
        Ok((image, rendered))
    })
}

#[derive(Default)]
pub(in crate::panel::instances) struct Thumbnails {
    pending: BTreeMap<usize, Task<()>>,
    ready: BTreeMap<usize, Result<Arc<RenderImage>, &'static str>>,
    previous: BTreeSet<usize>,
}

impl Thumbnails {
    pub(in crate::panel::instances) fn new<T: 'static>(cx: &mut Context<'_, T>) -> Entity<Self> {
        let cache = cx.new(|cx| {
            cx.on_release(|cache: &mut Self, cx| {
                for image in cache.ready.values().flatten() {
                    defer_drop_image(image.clone(), cx);
                }
            })
            .detach();
            Self::default()
        });
        cx.observe(&cache, |_, _, cx| cx.notify()).detach();
        cache
    }

    pub(in crate::panel::instances) fn prepare<F>(
        &mut self,
        indices: BTreeSet<usize>,
        request: impl Fn(usize) -> F,
        cx: &mut Context<'_, Self>,
    ) where
        F: Future<Output = Result<Vec<u8>, BrowseError>> + Send + 'static,
    {
        // Virtual lists request the measurement row and the viewport separately.
        let keep = |i: &usize| indices.contains(i) || self.previous.contains(i);
        self.pending.retain(|i, _| keep(i));
        self.ready.retain(|i, image| {
            if keep(i) {
                return true;
            }
            if let Ok(image) = image {
                defer_drop_image(image.clone(), cx);
            }
            false
        });
        for &index in &indices {
            if self.pending.len() >= 2 {
                break;
            }
            if self.ready.contains_key(&index) || self.pending.contains_key(&index) {
                continue;
            }
            let decoded = decode_png(request(index), Purpose::Thumbnail, cx);
            let task = cx.spawn(async move |cache, cx| {
                let image = decoded.await.map(|(_, rendered)| rendered);
                cache
                    .update(cx, |cache, cx| {
                        cache.pending.remove(&index);
                        cache.ready.insert(index, image);
                        cx.notify();
                    })
                    .unwrap_or_else(|error| tracing::debug!(%error, "Gallery closed"));
            });
            self.pending.insert(index, task);
        }
        self.previous = indices;
    }

    pub(in crate::panel::instances) fn render(
        &self,
        index: usize,
        position: usize,
        radius: Pixels,
        cx: &App,
    ) -> AnyElement {
        match self.ready.get(&index) {
            Some(Ok(image)) => img(image.clone())
                .absolute()
                .inset_0()
                .size_full()
                .rounded(radius)
                .object_fit(ObjectFit::Cover)
                .debug_selector(move || format!("thumbnail-{position}"))
                .into_any_element(),
            Some(Err(key)) => div()
                .p_3()
                .text_sm()
                .debug_selector(move || format!("thumbnail-broken-{position}"))
                .child(tr(cx, key))
                .into_any_element(),
            None => div().into_any_element(),
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/app/src/panel/instances/library/screenshot_images.rs"]
mod tests;
