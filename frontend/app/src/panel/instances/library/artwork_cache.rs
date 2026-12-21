// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_content_render::ContentImages;
use axlauncher_core::desktop::{
    content_catalog::Provider,
    instance_model::{Instance, InstanceId},
    instance_queries::InstanceArt,
};
use axlauncher_ui as gpui;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, Div, FontWeight, Image, ImageFormat, Img, IntoElement, ObjectFit, Pixels,
    RenderOnce, Window, div, img, library, project_cover, px,
};

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, hash_map::Entry},
    sync::Arc,
};

pub(super) type Project = (Provider, String);
pub(super) use axlauncher_core::desktop::discovery::PackArtwork as Images;

const BANNER_RADIUS: Pixels = px(13.);

fn rounded_image(image: Img, radius: Pixels) -> Img {
    image
        .size_full()
        .object_fit(ObjectFit::Cover)
        .rounded(radius)
}

#[derive(Clone)]
enum ArtSource {
    Custom(Arc<Image>),
    Project(ContentImages, String),
}

impl ArtSource {
    fn picture(self, window: &mut Window, cx: &mut App) -> Option<Img> {
        match self {
            Self::Custom(image) => Some(img(image)),
            Self::Project(images, url) => images.load(&url, window, cx).map(img),
        }
    }
}

// Opening the menu runs in an input handler. Only the rendered row can subscribe to image loads.
#[derive(Clone, IntoElement)]
struct PickerArt {
    icon: Option<ArtSource>,
    letters: String,
}

impl RenderOnce for PickerArt {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let picture = self.icon.and_then(|icon| icon.picture(window, cx));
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
            .when(picture.is_none(), |well| well.child(self.letters))
            .children(picture.map(|image| rounded_image(image, px(9.))))
    }
}

pub(super) struct Artwork {
    custom: HashMap<(InstanceId, InstanceArt), CustomArt>,
    images: ContentImages,
    projects: BTreeMap<Project, Images>,
    loading: BTreeSet<Project>,
}

#[derive(Default)]
pub(super) struct CustomArt {
    image: Option<Arc<Image>>,
    busy: bool,
    error: Option<String>,
}

impl CustomArt {
    pub(super) fn busy(&self) -> bool {
        self.busy
    }
    pub(super) fn can_reset(&self) -> bool {
        self.image.is_some() || self.error.is_some()
    }
    pub(super) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    fn finish(&mut self, result: Result<Option<Vec<u8>>, String>) {
        self.busy = false;
        match result {
            Ok(bytes) => {
                self.image = bytes.map(|data| Arc::new(Image::from_bytes(ImageFormat::Png, data)));
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
    }
}

impl Artwork {
    pub(super) fn custom(&self, key: (InstanceId, InstanceArt)) -> Option<&CustomArt> {
        self.custom.get(&key)
    }

    pub(super) fn begin_edit(&mut self, key: (InstanceId, InstanceArt)) -> bool {
        let art = self.custom.entry(key).or_default();
        if art.busy {
            return false;
        }
        art.busy = true;
        true
    }

    pub(super) fn complete(
        &mut self,
        key: (InstanceId, InstanceArt),
        result: Option<Result<Option<Vec<u8>>, String>>,
    ) {
        if let Some(art) = self.custom.get_mut(&key) {
            match result {
                Some(result) => art.finish(result),
                None => art.busy = false,
            }
        }
    }

    pub(super) fn requests<'a>(
        &mut self,
        entries: impl Iterator<Item = &'a Instance>,
    ) -> Vec<((InstanceId, InstanceArt), Instance)> {
        let mut requests = Vec::new();
        let mut current = HashSet::new();
        for entry in entries {
            current.insert(entry.id());
            self.queue_art(entry, &mut requests);
        }
        self.custom
            .retain(|(id, _), art| current.contains(id) || art.busy);
        requests
    }

    fn reserve(&mut self, key: (InstanceId, InstanceArt)) -> bool {
        let Entry::Vacant(slot) = self.custom.entry(key) else {
            return false;
        };
        slot.insert(CustomArt {
            busy: true,
            ..Default::default()
        });
        true
    }

    fn queue_art(
        &mut self,
        entry: &Instance,
        requests: &mut Vec<((InstanceId, InstanceArt), Instance)>,
    ) {
        for kind in [InstanceArt::Icon, InstanceArt::Cover] {
            let key = (entry.id(), kind);
            requests.extend(self.reserve(key).then(|| (key, entry.clone())));
        }
    }

    pub(super) fn pending_projects<'a>(
        &mut self,
        entries: impl Iterator<Item = &'a Instance>,
    ) -> Vec<Project> {
        entries
            .filter_map(key)
            .filter(|key| !self.projects.contains_key(key) && self.loading.insert(key.clone()))
            .collect()
    }

    pub(super) fn store_project(&mut self, key: Project, images: Option<Images>) {
        self.loading.remove(&key);
        if let Some(images) = images {
            self.projects.insert(key, images);
        }
    }

    pub(super) fn instance_art(
        &self,
        entry: &Instance,
        large: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> (Div, Div) {
        let cover = self.picture(entry, InstanceArt::Cover, window, cx);
        let fallback = cover.is_none();
        let cover = if large {
            div()
                .relative()
                .w_full()
                .rounded(BANNER_RADIUS)
                .overflow_hidden()
                .children(cover.map(|image| rounded_image(image, BANNER_RADIUS)))
        } else {
            project_cover(cover, cx)
        }
        .when(fallback, |v| v.child(library::landscape(entry.name())))
        .when(large, |v| {
            v.child(library::banner_shade().rounded(BANNER_RADIUS))
        });
        (cover, self.instance_badge(entry, large, window, cx))
    }

    /// The instance's cover, or a generated landscape when it has none.
    pub(super) fn cover(&self, entry: &Instance, window: &mut Window, cx: &mut App) -> AnyElement {
        self.picture(entry, InstanceArt::Cover, window, cx)
            .map(|image| {
                image
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .into_any_element()
            })
            .unwrap_or_else(|| {
                library::landscape(entry.name())
                    .size_full()
                    .into_any_element()
            })
    }

    pub(super) fn instance_badge(
        &self,
        entry: &Instance,
        large: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let icon = self.picture(entry, InstanceArt::Icon, window, cx);
        let initials = initials(entry);
        let radius = px(if large { 18. } else { 16. });
        div()
            .size(px(if large { 82. } else { 56. }))
            .rounded(radius)
            .flex_shrink_0()
            .border_2()
            .border_color(library::surface(cx))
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
        let art = PickerArt {
            icon: self.source(entry, InstanceArt::Icon),
            letters: initials(entry),
        };
        move |_| art.clone().into_any_element()
    }

    fn picture(
        &self,
        entry: &Instance,
        kind: InstanceArt,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Img> {
        self.source(entry, kind)?.picture(window, cx)
    }

    fn source(&self, entry: &Instance, kind: InstanceArt) -> Option<ArtSource> {
        let custom = self
            .custom
            .get(&(entry.id(), kind))
            .and_then(|art| art.image.clone());
        if let Some(image) = custom {
            return Some(ArtSource::Custom(image));
        }
        let urls = self.projects.get(&key(entry)?)?;
        let url = match kind {
            InstanceArt::Cover => urls.cover.as_deref()?,
            InstanceArt::Icon => urls.icon.as_deref()?,
        };
        Some(ArtSource::Project(self.images.clone(), url.to_owned()))
    }

    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            custom: HashMap::new(),
            images: crate::project_content::renderer().images(cx),
            projects: BTreeMap::new(),
            loading: BTreeSet::new(),
        }
    }
}

fn key(entry: &Instance) -> Option<Project> {
    let link = entry.pack_link()?;
    Some((
        Provider::from(link.project.platform()?),
        link.project.id().to_owned(),
    ))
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

#[cfg(test)]
#[path = "../../../../../../tests/frontend/app/src/panel/instances/library/artwork_cache.rs"]
mod tests;
