// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::{
    instance_model::{Instance, InstanceId},
    instance_queries::{ArtworkImage, InstanceArt},
};
use axlauncher_ui::{
    AnyElement, App, Div, FontWeight, Image, ImageFormat, Img, IntoElement, ObjectFit, Pixels, div,
    h_flex, img, instance_cover, library, px,
};
use axlauncher_ui::{RenderImage, Task, defer_drop_image, kit::base::ElementExt as _, prelude::*};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
};

use super::cube_cover::default_cover;

const BANNER_RADIUS: Pixels = px(13.);

fn rounded_image(image: Img, radius: Pixels) -> Img {
    image
        .size_full()
        .object_fit(ObjectFit::Cover)
        .rounded(radius)
}

fn banner_cover(image: Img) -> Div {
    div()
        .relative()
        .w_full()
        .rounded_t(BANNER_RADIUS)
        .overflow_hidden()
        .text_color(library::banner_text())
        .child(
            image
                .size_full()
                .object_fit(ObjectFit::Cover)
                .rounded_t(BANNER_RADIUS),
        )
        .child(library::banner_shade().rounded_t(BANNER_RADIUS))
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct ArtKey {
    pub(super) id: InstanceId,
    pub(super) directory: PathBuf,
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
    visible: Rc<RefCell<Vec<ArtKey>>>,
    notified: bool,
}

#[derive(Default)]
pub(super) struct ArtState {
    image: Option<CachedImage>,
    operation: Option<Rc<()>>,
    reading: Option<Task<()>>,
    error: Option<String>,
}

pub(super) struct Request {
    key: ArtKey,
    token: Rc<()>,
}

pub(super) struct CachedImage {
    custom: bool,
    pixels: Arc<Decoded>,
}

struct Decoded {
    id: u64,
    image: Arc<RenderImage>,
}

impl CachedImage {
    pub(super) fn decode(
        source: ArtworkImage,
        renderer: axlauncher_ui::SvgRenderer,
    ) -> Result<Self, String> {
        let (custom, bytes) = match source {
            ArtworkImage::Custom(bytes) => (true, bytes),
            ArtworkImage::Pack(bytes) => (false, bytes),
        };
        let png = Image::from_bytes(ImageFormat::Png, bytes);
        let image = png.to_image_data(renderer).map_err(|e| e.to_string())?;
        Ok(Self {
            custom,
            pixels: Arc::new(Decoded {
                id: png.id(),
                image,
            }),
        })
    }
}

impl ArtState {
    pub(super) fn busy(&self) -> bool {
        self.operation.is_some()
    }

    pub(super) fn can_reset(&self) -> bool {
        self.image.as_ref().is_some_and(|image| image.custom) || self.error.is_some()
    }

    pub(super) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn retain(&mut self, visible: bool, cx: &mut App) -> bool {
        if visible || (self.busy() && self.reading.is_none()) {
            return true;
        }
        self.release(cx);
        false
    }

    fn release(&mut self, cx: &mut App) {
        if let Some(last) = self
            .image
            .take()
            .and_then(|image| Arc::into_inner(image.pixels))
        {
            defer_drop_image(last.image, cx);
        }
    }
}

impl Artwork {
    pub(super) fn state(&self, entry: &Instance, kind: InstanceArt) -> Option<&ArtState> {
        self.entries.get(&ArtKey::new(entry, kind))
    }

    pub(super) fn begin_edit(&mut self, entry: &Instance, kind: InstanceArt) -> Option<Request> {
        let key = ArtKey::new(entry, kind);
        let state = self.entries.entry(key.clone()).or_default();
        if state.busy() {
            return None;
        }
        let token = Rc::new(());
        state.operation = Some(token.clone());
        Some(Request { key, token })
    }

    pub(super) fn begin_frame(&mut self) {
        self.notified = false;
    }

    pub(super) fn complete(
        &mut self,
        request: Request,
        mut result: Option<Result<Option<CachedImage>, String>>,
        cx: &mut App,
    ) -> bool {
        if let Some(Ok(Some(image))) = &mut result {
            self.share(image);
        }
        let Some(state) = self.entries.get_mut(&request.key) else {
            return false;
        };
        if !state
            .operation
            .as_ref()
            .is_some_and(|token| Rc::ptr_eq(token, &request.token))
        {
            return false;
        }
        state.operation = None;
        state.reading = None;
        match result {
            None => (),
            Some(Err(error)) => state.error = Some(error),
            Some(Ok(image)) => {
                state.error = None;
                state.release(cx);
                state.image = image;
            }
        }
        !std::mem::replace(&mut self.notified, true)
    }

    fn share(&self, image: &mut CachedImage) {
        let mut cached = self
            .entries
            .values()
            .filter_map(|state| state.image.as_ref());
        if let Some(other) = cached.find(|other| other.pixels.id == image.pixels.id) {
            image.pixels = other.pixels.clone();
        }
    }

    pub(super) fn track<E: ParentElement>(
        &self,
        element: E,
        entry: &Instance,
        kind: InstanceArt,
    ) -> E {
        self.watch(element, ArtKey::new(entry, kind))
    }

    fn watch<E: ParentElement>(&self, element: E, key: ArtKey) -> E {
        let visible = self.visible.clone();
        element.on_prepaint(move |bounds, window, _| {
            visible.borrow_mut().extend(
                bounds
                    .intersects(&window.content_mask().bounds)
                    .then_some(key),
            );
        })
    }

    pub(super) fn require(&self, entry: &Instance, kind: InstanceArt) {
        self.visible.borrow_mut().push(ArtKey::new(entry, kind));
    }

    pub(super) fn reconcile(&mut self, cx: &mut App) -> Vec<ArtKey> {
        let mut visible = self.visible.take();
        let mut seen = HashSet::new();
        visible.retain(|key| seen.insert(key.clone()));
        self.retain(&seen, cx);
        let reading = self
            .entries
            .values()
            .filter(|state| state.reading.is_some())
            .count();
        visible.retain(|key| !self.entries.contains_key(key));
        visible.truncate(4_usize.saturating_sub(reading));
        visible
    }

    pub(super) fn read(
        &mut self,
        entry: &Instance,
        kind: InstanceArt,
        start: impl FnOnce(Request) -> Task<()>,
    ) {
        if let Some(request) = self.begin_edit(entry, kind) {
            let key = request.key.clone();
            self.entries.entry(key).or_default().reading = Some(start(request));
        }
    }

    pub(super) fn clear(&mut self, cx: &mut App) {
        for (_, mut state) in self.entries.drain() {
            state.release(cx);
        }
    }

    pub(super) fn invalidate(&mut self, cx: &mut App) {
        self.visible.borrow_mut().clear();
        self.retain(&HashSet::new(), cx);
    }

    fn retain(&mut self, visible: &HashSet<ArtKey>, cx: &mut App) {
        self.entries
            .retain(|key, state| state.retain(visible.contains(key), cx));
    }

    fn image(&self, entry: &Instance, kind: InstanceArt) -> Option<Arc<RenderImage>> {
        let cached = self.state(entry, kind)?.image.as_ref()?;
        Some(cached.pixels.image.clone())
    }

    pub(super) fn instance_art(&self, entry: &Instance, large: bool, cx: &App) -> (Div, Div) {
        let image = self.cover(entry);
        let cover = if large {
            banner_cover(image)
        } else {
            instance_cover(Some(image), cx)
        };
        (
            self.track(cover, entry, InstanceArt::Cover),
            self.instance_badge(entry, large, cx),
        )
    }

    pub(super) fn fallback(entry: &Instance) -> Img {
        img(default_cover(entry))
            .size_full()
            .object_fit(ObjectFit::Cover)
    }

    pub(super) fn cover_ready(&self, entry: &Instance) -> bool {
        self.state(entry, InstanceArt::Cover)
            .is_some_and(|state| state.image.is_some() || !state.busy())
    }

    pub(super) fn cover(&self, entry: &Instance) -> Img {
        self.image(entry, InstanceArt::Cover).map_or_else(
            || Self::fallback(entry),
            |image| img(image).size_full().object_fit(ObjectFit::Cover),
        )
    }

    pub(super) fn instance_badge(&self, entry: &Instance, large: bool, cx: &App) -> Div {
        let icon = self.image(entry, InstanceArt::Icon).map(img);
        let initials = initials(entry);
        let ring = px(if large { 2. } else { 4. });
        let radius = px(if large { 22. } else { 14. });
        let artwork = h_flex()
            .size_full()
            .rounded(radius)
            .overflow_hidden()
            .justify_center()
            .bg(axlauncher_ui::SurfaceLevels::current(cx).raised)
            .font_weight(FontWeight::BOLD)
            .text_size(px(if large { 28. } else { 19. }))
            .when(icon.is_none(), |v| v.child(initials))
            .children(icon.map(|image| rounded_image(image, radius)));
        let badge = div()
            .size(px(if large { 82. } else { 58. }))
            .rounded(radius + ring)
            .flex_shrink_0()
            .p(ring)
            .bg(axlauncher_ui::SurfaceLevels::current(cx).card)
            .when(large, |badge| {
                badge.shadow(axlauncher_ui::artwork_shadow(cx))
            })
            .child(artwork);
        self.track(badge, entry, InstanceArt::Icon)
    }

    pub(super) fn calendar_icon(&self, entry: &Instance, cx: &App) -> Div {
        let icon = self.image(entry, InstanceArt::Icon);
        let badge = h_flex()
            .size(px(28.))
            .flex_shrink_0()
            .justify_center()
            .rounded(px(6.))
            .bg(axlauncher_ui::SurfaceLevels::current(cx).card)
            .text_xs()
            .font_weight(FontWeight::BOLD)
            .when(icon.is_none(), |v| v.child(initials(entry)))
            .children(icon.map(|image| rounded_image(img(image), px(6.))));
        self.track(badge, entry, InstanceArt::Icon)
    }

    pub(super) fn picker_art(entry: &Instance) -> impl Fn(&Self, &App) -> AnyElement + use<> {
        let key = ArtKey::new(entry, InstanceArt::Icon);
        let letters = initials(entry);
        move |art, cx| art.picker_tile(&key, &letters, cx)
    }

    fn picker_tile(&self, key: &ArtKey, letters: &str, cx: &App) -> AnyElement {
        let icon = self
            .entries
            .get(key)
            .and_then(|state| state.image.as_ref())
            .map(|image| image.pixels.image.clone());
        let tile = div()
            .size(px(36.))
            .flex_shrink_0()
            .rounded(px(9.))
            .bg(axlauncher_ui::SurfaceLevels::current(cx).floor)
            .flex()
            .items_center()
            .justify_center()
            .font_weight(FontWeight::BOLD)
            .text_sm()
            .when(icon.is_none(), |well| well.child(letters.to_owned()))
            .children(icon.map(|image| rounded_image(img(image), px(9.))));
        self.watch(tile, key.clone()).into_any_element()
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
