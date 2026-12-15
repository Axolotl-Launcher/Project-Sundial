// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::RootView;
use axlauncher_content_render::ContentImages;
use axlauncher_core::desktop::{
    content_catalog::Provider, discovery::pack_artwork, instance_model::Instance,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{App, Context, Div, FontWeight, ObjectFit, Window, div, img, library, px};
use futures::{StreamExt, stream};
use std::collections::{BTreeMap, BTreeSet};

type Project = (Provider, String);
type Images = (Option<String>, Option<String>);

pub(super) struct Artwork {
    images: ContentImages,
    projects: BTreeMap<Project, Images>,
    loading: BTreeSet<Project>,
}

impl Artwork {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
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

impl RootView {
    pub(in crate::panel) fn load_pack_artwork(&mut self, cx: &mut Context<'_, Self>) {
        let art = &mut self.library.art;
        let projects: Vec<_> = self
            .instances
            .entries()
            .filter_map(key)
            .filter(|key| !art.projects.contains_key(key) && art.loading.insert(key.clone()))
            .collect();
        if projects.is_empty() {
            return;
        }
        let events = self.events.clone();
        cx.spawn(async move |view, cx| {
            Self::fetch_artwork(view, cx, projects, events).await;
        })
        .detach();
    }

    pub(super) fn instance_art(
        &self,
        entry: &Instance,
        large: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> (Div, Div) {
        let art = &self.library.art;
        let urls = key(entry).and_then(|key| art.projects.get(&key));
        let cover = urls
            .and_then(|u| u.0.as_deref())
            .and_then(|url| art.images.load(url, window, cx));
        let icon = urls
            .and_then(|u| u.1.as_deref())
            .and_then(|url| art.images.load(url, window, cx));
        let cover = div()
            .relative()
            .w_full()
            .rounded(px(13.))
            .overflow_hidden()
            .when(cover.is_none(), |v| {
                v.child(library::landscape(entry.name()))
            })
            .children(cover.map(|image| img(image).size_full().object_fit(ObjectFit::Cover)))
            .when(large, |v| v.child(library::banner_shade()));
        let initials = entry
            .name()
            .split_whitespace()
            .filter_map(|word| word.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase();
        let badge = div()
            .size(px(if large { 82. } else { 56. }))
            .rounded(px(if large { 18. } else { 13. }))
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
            .children(icon.map(|image| img(image).size_full().object_fit(ObjectFit::Cover)));
        (cover, badge)
    }

    async fn fetch_artwork(
        view: axlauncher_ui::WeakEntity<RootView>,
        cx: &mut axlauncher_ui::AsyncApp,
        projects: Vec<Project>,
        events: axlauncher_core::desktop::events::DesktopEvents,
    ) -> Option<()> {
        let mut pending = stream::iter(projects)
            .map(|key| request_art(&events, key))
            .buffer_unordered(4);
        while let Some((key, result)) = pending.next().await {
            let images = result
                .inspect_err(|error| tracing::debug!(%error,"Pack artwork unavailable"))
                .ok();
            view.update(cx, |view, cx| view.store_artwork(key, images, cx))
                .ok()?;
        }
        Some(())
    }

    fn store_artwork(
        &mut self,
        key: Project,
        images: Option<Images>,
        cx: &mut Context<'_, RootView>,
    ) {
        self.library.art.loading.remove(&key);
        if let Some(images) = images {
            self.library.art.projects.insert(key, images);
            cx.notify();
        }
    }
}
async fn request_art(
    events: &axlauncher_core::desktop::events::DesktopEvents,
    key: Project,
) -> (
    Project,
    Result<Images, axlauncher_core::desktop::discovery::LookupError>,
) {
    let value = pack_artwork(events, key.0, key.1.clone()).await;
    (key, value)
}
