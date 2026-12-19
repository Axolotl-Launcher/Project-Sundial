// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_content_render::ContentImages;
use axlauncher_core::desktop::{
    content_catalog::Provider,
    instance_model::{Instance, InstanceId},
    instance_queries::InstanceArt,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    App, Div, FontWeight, Image, ImageFormat, Img, ObjectFit, Pixels, Window, div, img, library,
    project_cover, px,
};

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, hash_map::Entry},
    sync::Arc,
};

pub(super) type Project = (Provider, String);
pub(super) type Images = (Option<String>, Option<String>);

const BANNER_RADIUS: Pixels = px(13.);

fn rounded_image(image: Img, radius: Pixels) -> Img {
    image
        .size_full()
        .object_fit(ObjectFit::Cover)
        .rounded(radius)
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

    pub(super) fn instance_badge(
        &self,
        entry: &Instance,
        large: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let icon = self.picture(entry, InstanceArt::Icon, window, cx);
        let initials = entry
            .name()
            .split_whitespace()
            .filter_map(|word| word.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase();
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

    fn picture(
        &self,
        entry: &Instance,
        kind: InstanceArt,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Img> {
        let custom = self
            .custom
            .get(&(entry.id(), kind))
            .and_then(|art| art.image.clone());
        let picture = if let Some(image) = custom {
            img(image)
        } else {
            let urls = self.projects.get(&key(entry)?)?;
            let url = match kind {
                InstanceArt::Cover => urls.0.as_deref()?,
                InstanceArt::Icon => urls.1.as_deref()?,
            };
            img(self.images.load(url, window, cx)?)
        };
        Some(picture)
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
