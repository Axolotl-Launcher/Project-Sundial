// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::RootView;
use super::artwork_cache::{Images, Project};
use axlauncher_core::desktop::{
    discovery::pack_artwork,
    instance_model::{Instance, InstanceId},
    instance_queries::{InstanceArt, load_artwork},
};
use axlauncher_ui::Context;
use futures::{StreamExt, stream};

impl RootView {
    pub(super) fn finish_art(
        &mut self,
        key: (InstanceId, InstanceArt),
        result: Option<Result<Option<Vec<u8>>, String>>,
        cx: &mut Context<'_, Self>,
    ) {
        self.library.art.complete(key, result);
        cx.notify();
    }

    fn load_custom_art(&mut self, cx: &mut Context<'_, Self>) {
        let requests = self.library.art.requests(self.instances.entries());
        if requests.is_empty() {
            return;
        }
        let events = self.events.clone();
        cx.spawn(async move |view, cx| Self::fetch_custom_art(view, cx, requests, events).await)
            .detach();
    }

    async fn fetch_custom_art(
        view: axlauncher_ui::WeakEntity<RootView>,
        cx: &mut axlauncher_ui::AsyncApp,
        requests: Vec<((InstanceId, InstanceArt), Instance)>,
        events: axlauncher_core::desktop::events::DesktopEvents,
    ) -> Option<()> {
        let mut pending = stream::iter(requests)
            .map(|(key, entry)| request_custom_art(&events, key, entry))
            .buffer_unordered(4);
        while let Some((key, result)) = pending.next().await {
            view.update(cx, |view, cx| view.finish_art(key, Some(result), cx))
                .ok()?;
        }
        Some(())
    }

    pub(in crate::panel) fn load_pack_artwork(&mut self, cx: &mut Context<'_, Self>) {
        self.load_custom_art(cx);
        let projects = self.library.art.pending_projects(self.instances.entries());
        if projects.is_empty() {
            return;
        }
        let events = self.events.clone();
        cx.spawn(async move |view, cx| {
            Self::fetch_artwork(view, cx, projects, events).await;
        })
        .detach();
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
        self.library.art.store_project(key, images);
        cx.notify();
    }
}
async fn request_custom_art(
    events: &axlauncher_core::desktop::events::DesktopEvents,
    key: (InstanceId, InstanceArt),
    entry: Instance,
) -> ((InstanceId, InstanceArt), Result<Option<Vec<u8>>, String>) {
    let result = load_artwork(key.1, events, &entry)
        .await
        .map_err(|error| error.to_string());
    (key, result)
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
