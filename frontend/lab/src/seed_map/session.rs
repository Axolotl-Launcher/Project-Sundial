// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Keep navigation state while releasing expensive work when leaving the map.

use super::{Mode, SeedMap, details, layouts, panels};
use axlauncher_core::desktop::data::DataRoot;
use axlauncher_ui::{Context, Window};

impl SeedMap {
    pub(crate) fn open(&mut self, root: Option<DataRoot>, cx: &mut Context<'_, Self>) {
        self.root = root;
        self.hold_workers();
        if let (Some(panel), Some(root), Some(world)) =
            (&self.details, self.root.clone(), self.world)
        {
            panel.update(cx, |view, cx| view.resume(root, world, cx));
        }
        self.load_history(cx);
        self.load_icons(cx);
        if self.surface_mode == Mode::Ores || self.side_open() {
            self.load_items(cx);
        }
        if self.world.is_none() || self.error.is_some() {
            self.generate(cx);
        } else {
            self.refresh(cx);
        }
    }

    pub(crate) fn close(&mut self, cx: &mut Context<'_, Self>) {
        self.chrome.nearby = panels::Nearby::default();
        if let Some(panel) = &self.details {
            panel.update(cx, details::Inspector::suspend);
        }
        self.cancel_analysis(cx);
        self.packs.loading = None;
        self.root = None;
        self.underground = None;
        self.layouts = layouts::MapLayouts::default();
        self.leases.clear();
        self.tiles.clear(cx);
        self.request_sharp(cx);
        self.ores.release();
        self.release_items(cx);
        self.release_icons(cx);
        self.drag = None;
        self.pointer = None;
        self.motion = None;
    }

    pub(crate) fn refresh_language(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.refresh_configuration_labels(window, cx);
        self.refresh_nearby_labels(window, cx);
        self.layouts.refresh_titles(cx);
        cx.notify();
        let Some(inspector) = &self.details else {
            return;
        };
        inspector.update(cx, |inspector, cx| {
            inspector.refresh_loot_labels(window, cx)
        });
    }
}
