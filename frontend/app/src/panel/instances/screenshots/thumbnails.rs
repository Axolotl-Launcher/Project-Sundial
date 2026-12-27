// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Gallery indices stay stable until a new scan drops the cache and its tasks.
use super::{Screenshots, timeline::Row};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, Context, Image, ImageFormat, ObjectFit, RenderImage, Task, defer_drop_image,
    div, img,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Default)]
pub(super) struct Thumbnails {
    pending: BTreeMap<usize, Task<()>>,
    ready: BTreeMap<usize, Option<Arc<RenderImage>>>,
    previous: BTreeSet<usize>,
}

impl Thumbnails {
    pub(super) fn clear(&mut self, cx: &mut App) {
        for image in std::mem::take(self).ready.into_values().flatten() {
            defer_drop_image(image, cx);
        }
    }

    fn retain(&mut self, indices: &BTreeSet<usize>, cx: &mut App) {
        let keep = |index: &usize| indices.contains(index) || self.previous.contains(index);
        self.pending.retain(|index, _| keep(index));
        let evicted = self.ready.extract_if(.., |index, _| !keep(index));
        for image in evicted.filter_map(|(_, image)| image) {
            defer_drop_image(image, cx);
        }
    }
}

impl Screenshots {
    pub(super) fn prepare_thumbnails<'a>(
        &mut self,
        rows: impl Iterator<Item = &'a Row>,
        cx: &mut Context<'_, Self>,
    ) {
        let indices: BTreeSet<_> = rows
            .filter_map(|row| match row {
                Row::Pictures(span) => self.visible.get(span.clone()),
                Row::Heading(..) => None,
            })
            .flatten()
            .copied()
            .collect();
        let cache = &mut self.thumbnails;
        // Virtual lists request the measurement row and the viewport separately.
        cache.retain(&indices, cx);
        let needed: Vec<_> = indices
            .iter()
            .copied()
            .filter(|i| !cache.ready.contains_key(i) && !cache.pending.contains_key(i))
            .take(2_usize.saturating_sub(cache.pending.len()))
            .collect();
        for index in needed {
            let shot = self.gallery.screenshots[index].clone();
            let task = Self::load_thumbnail(index, shot, self.events.clone(), cx);
            cache.pending.insert(index, task);
        }
        cache.previous = indices;
    }

    fn load_thumbnail(
        index: usize,
        shot: super::Screenshot,
        events: super::DesktopEvents,
        cx: &Context<'_, Self>,
    ) -> Task<()> {
        let renderer = cx.svg_renderer();
        let decoded = cx.background_spawn(async move {
            let bytes = shot
                .thumbnail(&events)
                .await
                .map_err(|error| error.to_string())?;
            Image::from_bytes(ImageFormat::Png, bytes)
                .to_image_data(renderer)
                .map_err(|error| error.to_string())
        });
        cx.spawn(async move |view, cx| {
            let image = decoded
                .await
                .inspect_err(|error| tracing::debug!(%error,"Screenshot thumbnail unavailable"))
                .ok();
            view.update(cx, |view, cx| view.thumbnail_loaded(index, image, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Gallery closed"));
        })
    }

    fn thumbnail_loaded(
        &mut self,
        index: usize,
        image: Option<Arc<RenderImage>>,
        cx: &mut Context<'_, Self>,
    ) {
        self.thumbnails.pending.remove(&index);
        self.thumbnails.ready.insert(index, image);
        cx.notify();
    }

    pub(super) fn thumbnail(&self, position: usize, cx: &App) -> AnyElement {
        match self.thumbnails.ready.get(&self.visible[position]) {
            Some(Some(image)) => img(image.clone())
                .absolute()
                .inset_0()
                .size_full()
                .rounded(super::CARD_RADIUS)
                .object_fit(ObjectFit::Cover)
                .debug_selector(move || format!("thumbnail-{position}"))
                .into_any_element(),
            Some(None) => div()
                .p_3()
                .text_sm()
                .debug_selector(move || format!("thumbnail-broken-{position}"))
                .child(tr(cx, "screenshots.broken"))
                .into_any_element(),
            None => div().into_any_element(),
        }
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/app/src/panel/instances/screenshots/thumbnails.rs"]
mod tests;
