// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::{
    instance_model::{Instance, InstanceId},
    instance_queries::{ArtworkImage, InstanceArt},
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, Div, FontWeight, Image, ImageFormat, Img, IntoElement, ObjectFit, Pixels, div,
    img, library, project_cover, px,
};
use std::{
    collections::{HashMap, HashSet, hash_map::Entry},
    path::PathBuf,
    sync::Arc,
};

const BANNER_RADIUS: Pixels = px(13.);

fn rounded_image(image: Img, radius: Pixels) -> Img {
    image
        .size_full()
        .object_fit(ObjectFit::Cover)
        .rounded(radius)
}

fn banner_cover(image: Option<Img>) -> Div {
    div()
        .relative()
        .w_full()
        .rounded(BANNER_RADIUS)
        .overflow_hidden()
        .when_some(image, |frame, image| {
            frame
                .text_color(library::banner_text())
                .child(rounded_image(image, BANNER_RADIUS))
                .child(library::banner_shade().rounded(BANNER_RADIUS))
        })
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct ArtKey {
    id: InstanceId,
    directory: PathBuf,
    pub(super) kind: InstanceArt,
}

impl ArtKey {
    fn new(entry: &Instance, kind: InstanceArt) -> Self {
        Self {
            id: entry.id(),
            directory: entry.location().directory().to_owned(),
            kind,
        }
    }
}

#[derive(Default)]
pub(super) struct Artwork {
    entries: HashMap<ArtKey, ArtState>,
}

#[derive(Default)]
pub(super) struct ArtState {
    image: Option<CachedImage>,
    busy: bool,
    error: Option<String>,
}

enum CachedImage {
    Custom(Arc<Image>),
    Pack(Arc<Image>),
}

impl From<ArtworkImage> for CachedImage {
    fn from(source: ArtworkImage) -> Self {
        let png = |bytes| Arc::new(Image::from_bytes(ImageFormat::Png, bytes));
        match source {
            ArtworkImage::Custom(bytes) => Self::Custom(png(bytes)),
            ArtworkImage::Pack(bytes) => Self::Pack(png(bytes)),
        }
    }
}

impl ArtState {
    pub(super) fn busy(&self) -> bool {
        self.busy
    }
    pub(super) fn can_reset(&self) -> bool {
        matches!(self.image, Some(CachedImage::Custom(_))) || self.error.is_some()
    }
    pub(super) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    fn begin_edit(&mut self) -> bool {
        if self.busy {
            return false;
        }
        self.busy = true;
        true
    }

    fn finish(&mut self, result: Option<Result<Option<ArtworkImage>, String>>) {
        self.busy = false;
        let Some(result) = result else { return };
        let image = match result {
            Ok(image) => image,
            Err(error) => {
                self.error = Some(error);
                return;
            }
        };
        self.error = None;
        self.image = image.map(CachedImage::from);
    }
}

impl Artwork {
    pub(super) fn state(&self, entry: &Instance, kind: InstanceArt) -> Option<&ArtState> {
        self.entries.get(&ArtKey::new(entry, kind))
    }

    pub(super) fn begin_edit(&mut self, entry: &Instance, kind: InstanceArt) -> Option<ArtKey> {
        let key = ArtKey::new(entry, kind);
        self.entries
            .entry(key.clone())
            .or_default()
            .begin_edit()
            .then_some(key)
    }

    pub(super) fn complete(
        &mut self,
        key: ArtKey,
        result: Option<Result<Option<ArtworkImage>, String>>,
    ) {
        if let Some(art) = self.entries.get_mut(&key) {
            art.finish(result);
        }
    }

    pub(super) fn requests<'a>(
        &mut self,
        entries: impl Iterator<Item = &'a Instance>,
    ) -> Vec<(ArtKey, Instance)> {
        let mut requests = Vec::new();
        let mut current = HashSet::new();
        for entry in entries {
            current.insert((entry.id(), entry.location().directory()));
            self.queue_art(entry, &mut requests);
        }
        self.entries
            .retain(|key, art| current.contains(&(key.id, key.directory.as_path())) || art.busy());
        requests
    }

    fn reserve(&mut self, key: ArtKey) -> bool {
        let Entry::Vacant(slot) = self.entries.entry(key) else {
            return false;
        };
        slot.insert(ArtState {
            busy: true,
            ..Default::default()
        });
        true
    }

    fn queue_art(&mut self, entry: &Instance, requests: &mut Vec<(ArtKey, Instance)>) {
        for kind in [InstanceArt::Icon, InstanceArt::Cover] {
            let key = ArtKey::new(entry, kind);
            requests.extend(self.reserve(key.clone()).then(|| (key, entry.clone())));
        }
    }

    fn image(&self, entry: &Instance, kind: InstanceArt) -> Option<Arc<Image>> {
        let state = self.state(entry, kind)?;
        let (CachedImage::Custom(image) | CachedImage::Pack(image)) = state.image.as_ref()?;
        Some(image.clone())
    }

    pub(super) fn instance_art(&self, entry: &Instance, large: bool, cx: &App) -> (Div, Div) {
        let image = self.image(entry, InstanceArt::Cover).map(img);
        let cover = if large {
            banner_cover(image)
        } else {
            project_cover(image, cx)
        };
        (cover, self.instance_badge(entry, large, cx))
    }

    pub(super) fn cover(&self, entry: &Instance) -> Option<Img> {
        self.image(entry, InstanceArt::Cover)
            .map(|image| img(image).size_full().object_fit(ObjectFit::Cover))
    }

    pub(super) fn instance_badge(&self, entry: &Instance, large: bool, cx: &App) -> Div {
        let icon = self.image(entry, InstanceArt::Icon).map(img);
        let initials = initials(entry);
        let radius = px(if large { 18. } else { 16. });
        div()
            .size(px(if large { 82. } else { 56. }))
            .rounded(radius)
            .flex_shrink_0()
            .border_2()
            .border_color(library::surface(cx))
            .shadow(if large {
                axlauncher_ui::artwork_shadow(cx)
            } else {
                axlauncher_ui::control_shadow(cx)
            })
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .bg(axlauncher_ui::SurfaceLevels::current(cx).raised)
            .font_weight(FontWeight::BOLD)
            .text_size(px(if large { 28. } else { 19. }))
            .when(icon.is_none(), |v| v.child(initials))
            .children(icon.map(|image| rounded_image(image, radius - px(2.))))
    }

    pub(super) fn picker_art(&self, entry: &Instance) -> impl Fn(&App) -> AnyElement + use<> {
        let icon = self.image(entry, InstanceArt::Icon);
        let letters = initials(entry);
        move |cx| {
            div()
                .size(px(36.))
                .flex_shrink_0()
                .rounded(px(9.))
                .bg(axlauncher_ui::SurfaceLevels::current(cx).floor)
                .flex()
                .items_center()
                .justify_center()
                .font_weight(FontWeight::BOLD)
                .text_sm()
                .when(icon.is_none(), |well| well.child(letters.clone()))
                .children(icon.clone().map(|image| rounded_image(img(image), px(9.))))
                .into_any_element()
        }
    }
}

fn initials(entry: &Instance) -> String {
    entry
        .name()
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .collect::<String>()
        .to_uppercase()
}

#[cfg(all(test, debug_assertions))]
#[path = "../../../../../../tests/frontend/app/src/panel/instances/library/artwork_cache.rs"]
mod tests;
