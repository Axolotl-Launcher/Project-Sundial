// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Load a selected structure on demand and restore the visible inspector on return.

use super::{DataRoot, Inspector, Layout, QueryError, Tab, World};
use axlauncher_core::desktop::seed_map::Renderer;
use axlauncher_ui::{AppContext, Context};
use std::sync::Arc;

impl Inspector {
    /// Keep the user's room, camera and filters across sidebar navigation.
    /// The decoded layout and its GPU image belong only to a visible map.
    pub(in crate::seed_map) fn suspend(&mut self, cx: &mut Context<'_, Self>) {
        self.loading = None;
        self.rendering = None;
        self.source = None;
        self.restoring |= self.layout.take().is_some();
        self.hover = None;
        self.drag = None;
        self.loot.release();
        self.discard_image(cx);
    }

    pub(in crate::seed_map) fn resume(
        &mut self,
        root: DataRoot,
        world: World,
        cx: &mut Context<'_, Self>,
    ) {
        if self.source.is_some() {
            return;
        }
        self.source = Some((root.clone(), world));
        self.error = None;
        let marker = self.marker;
        let job = cx.background_spawn(async move {
            Renderer::acquire(0)?.structure(&root, world, marker).await
        });
        self.loading = Some(cx.spawn(async move |view, cx| {
            let result = job.await;
            let _ = view.update(cx, |panel, cx| panel.loaded(result, cx));
        }));
    }

    pub(super) fn loaded(
        &mut self,
        result: Result<Layout, QueryError>,
        cx: &mut Context<'_, Self>,
    ) {
        self.loading = None;
        let layout = match result {
            Ok(layout) => layout,
            Err(error) => {
                self.error = Some(error);
                cx.notify();
                return;
            }
        };
        let restoring = std::mem::take(&mut self.restoring);
        if restoring {
            // The same marker and world produce the same part and container IDs.
            self.layout = Some(Arc::new(layout));
        } else {
            self.install_layout(layout, cx);
            self.align_source(cx);
        }
        if self.tab == Tab::Loot && (restoring || self.area_source.is_none()) {
            self.load_loot(cx);
        }
        self.redraw(cx);
    }

    fn align_source(&mut self, cx: &mut Context<'_, Self>) {
        let source = self.area_source;
        match source {
            Some(id) if self.align_container(id, cx) => self.tab = Tab::Layout,
            Some(_) => self.tab = Tab::Loot,
            None => {}
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/lab/src/seed_map/details/loading.rs"]
mod tests;
