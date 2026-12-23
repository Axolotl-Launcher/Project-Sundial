// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{RootView, artwork_cache::ArtKey};
use axlauncher_core::desktop::{
    instance_model::Instance,
    instance_queries::{ArtworkImage, load_artwork},
};
use axlauncher_ui::Context;
use futures::{StreamExt, stream};

impl RootView {
    pub(super) fn finish_art(
        &mut self,
        key: ArtKey,
        result: Option<Result<Option<ArtworkImage>, String>>,
        cx: &mut Context<'_, Self>,
    ) {
        self.library.art.complete(key, result);
        cx.notify();
    }

    pub(in crate::panel) fn load_instance_artwork(&mut self, cx: &mut Context<'_, Self>) {
        let requests = self.library.art.requests(self.instances.entries());
        if requests.is_empty() {
            return;
        }
        let events = self.events.clone();
        cx.spawn(async move |view, cx| Self::fetch_artwork(view, cx, requests, events).await)
            .detach();
    }

    async fn fetch_artwork(
        view: axlauncher_ui::WeakEntity<RootView>,
        cx: &mut axlauncher_ui::AsyncApp,
        requests: Vec<(ArtKey, Instance)>,
        events: axlauncher_core::desktop::events::DesktopEvents,
    ) -> Option<()> {
        let mut pending = stream::iter(requests)
            .map(|(key, entry)| request_artwork(&events, key, entry))
            .buffer_unordered(4);
        while let Some((key, result)) = pending.next().await {
            view.update(cx, |view, cx| view.finish_art(key, Some(result), cx))
                .ok()?;
        }
        Some(())
    }
}

async fn request_artwork(
    events: &axlauncher_core::desktop::events::DesktopEvents,
    key: ArtKey,
    entry: Instance,
) -> (ArtKey, Result<Option<ArtworkImage>, String>) {
    let result = load_artwork(key.kind, events, &entry)
        .await
        .map_err(|error| error.to_string());
    (key, result)
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/app/src/panel/instances/library/artwork.rs"]
mod tests;
