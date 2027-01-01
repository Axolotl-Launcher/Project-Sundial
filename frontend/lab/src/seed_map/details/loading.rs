// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{DataRoot, Inspector, Layout, QueryError, Tab, World};
use axlauncher_core::desktop::seed_map::Renderer;
use axlauncher_ui::{AppContext, Context};
use std::sync::Arc;

impl Inspector {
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
            axlauncher_expected_discard::discard_expected(
                view.update(cx, |panel, cx| panel.loaded(result, cx)),
                axlauncher_expected_discard::DiscardReason::EntityGone,
            );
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
