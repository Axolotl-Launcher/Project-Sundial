// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    RootView,
    artwork_cache::{ArtKey, CachedImage, Request},
};
use axlauncher_core::desktop::instance_queries::{ArtworkImage, load_artwork};
use axlauncher_ui::{AppContext, AsyncApp, Context, SvgRenderer, Task, Window};

type ArtworkResult<T> = Option<Result<Option<T>, String>>;

async fn decode(
    result: ArtworkResult<ArtworkImage>,
    renderer: SvgRenderer,
    cx: &AsyncApp,
) -> ArtworkResult<CachedImage> {
    let image = match result? {
        Ok(Some(image)) => image,
        Ok(None) => return Some(Ok(None)),
        Err(error) => return Some(Err(error)),
    };
    Some(
        cx.background_spawn(async move { CachedImage::decode(image, renderer).map(Some) })
            .await,
    )
}

impl RootView {
    pub(in crate::panel) fn resolved_cover(
        &self,
        entry: &super::Instance,
        id: axlauncher_ui::ElementId,
        window: &mut Window,
        cx: &mut axlauncher_ui::App,
    ) -> Option<axlauncher_ui::Img> {
        use axlauncher_ui::Styled;
        let art = &self.library.art;
        let ready = art.cover_ready(entry);
        let opacity = axlauncher_ui::motion::image_reveal((id, "cover"), ready, window, cx);
        ready.then(|| art.cover(entry).opacity(opacity))
    }

    pub(in crate::panel) fn collect_artwork(
        &mut self,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.library.art.begin_frame();
        cx.defer_in(window, |view, _, cx| view.load_visible_artwork(cx));
    }

    fn load_visible_artwork(&mut self, cx: &mut Context<'_, Self>) {
        for key in self.library.art.reconcile(cx) {
            self.load_art_key(key, cx);
        }
    }

    fn load_art_key(&mut self, key: ArtKey, cx: &Context<'_, Self>) {
        let Some(entry) = self
            .instances
            .find(&key.directory)
            .filter(|e| e.id() == key.id)
        else {
            return;
        };
        let reply = load_artwork(key.kind, &self.events, entry);
        let operation = async move { Some(reply.await.map_err(|e| e.to_string())) };
        self.library.art.read(entry, key.kind, |request| {
            Self::art_task(request, operation, cx)
        });
    }

    pub(in crate::panel) fn invalidate_artwork(&mut self, cx: &mut axlauncher_ui::App) {
        self.library.art.invalidate(cx);
    }

    pub(super) fn art_task(
        request: Request,
        operation: impl Future<Output = ArtworkResult<ArtworkImage>> + 'static,
        cx: &Context<'_, Self>,
    ) -> Task<()> {
        let renderer = cx.svg_renderer();
        cx.spawn(async move |view, cx| {
            let result = decode(operation.await, renderer, cx).await;
            view.update(cx, |view, cx| view.finish_art(request, result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Artwork owner closed"));
        })
    }

    fn finish_art(
        &mut self,
        request: Request,
        result: ArtworkResult<CachedImage>,
        cx: &mut Context<'_, Self>,
    ) {
        if self.library.art.complete(request, result, cx) {
            cx.notify();
        }
    }
}
