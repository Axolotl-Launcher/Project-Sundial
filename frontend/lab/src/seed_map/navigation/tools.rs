// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Seed, spawn and keyboard shortcuts that keep the map usable without a pointer.

use super::SeedMap;
use axlauncher_core::desktop::{
    seed_history::SeedSource,
    seed_map::{
        Dimension, Renderer, World,
        world_import::{ImportedWorld, read_world},
    },
};
use axlauncher_ui::choose_directory;
use axlauncher_ui::{AppContext, Context, KeyDownEvent, Window};

/// Nether coordinates map to Overworld coordinates at a ratio of one to eight.
const NETHER_RATIO: f64 = 8.;
/// Keyboard panning never moves less than this many blocks.
const MIN_KEY_PAN: f64 = 64.;
/// Keyboard panning moves this fraction of the shorter viewport side.
const KEY_PAN_FRACTION: f64 = 0.18;

/// The view before a linked dimension switch, restored on an unchanged round trip.
#[derive(Clone, Copy)]
pub(super) struct Linked {
    target: Dimension,
    converted: [f64; 2],
    center: [f64; 2],
    pin: Option<[i32; 2]>,
}

/// Converts a block position between the Overworld and the Nether.
pub(super) fn linked_position(at: [f64; 2], from: Dimension, to: Dimension) -> Option<[f64; 2]> {
    match (from, to) {
        (Dimension::Nether, Dimension::Overworld) => Some(at.map(|v| v * NETHER_RATIO)),
        (Dimension::Overworld, Dimension::Nether) => Some(at.map(|v| (v / NETHER_RATIO).floor())),
        _ => None,
    }
}

fn read_task(
    cx: &axlauncher_ui::AsyncWindowContext,
    folder: std::path::PathBuf,
) -> axlauncher_ui::Task<std::io::Result<ImportedWorld>> {
    cx.background_spawn(async move { read_world(&folder) })
}

impl SeedMap {
    pub(super) fn randomize_seed(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let seed = fastrand::i64(..).to_string();
        self.seed_source = Some(SeedSource::Random);
        self.seed
            .update(cx, |field, cx| field.set_value(seed, window, cx));
        self.generate(cx);
    }

    pub(super) fn import_world(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let selection = choose_directory("Choose a Minecraft world folder", cx);
        cx.spawn_in(window, async move |view, cx| {
            let read = match selection.await {
                Ok(Some(folder)) => read_task(cx, folder).await,
                Ok(None) => return,
                Err(error) => Err(std::io::Error::other(error)),
            };
            let update = view.update_in(cx, |lab, window, cx| lab.world_imported(read, window, cx));
            update.unwrap_or_else(|error| tracing::debug!(%error, "Seed map closed"));
        })
        .detach();
    }

    fn world_imported(
        &mut self,
        read: std::io::Result<ImportedWorld>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let world = match read {
            Ok(world) => world,
            Err(error) => {
                self.notice = Some(error.to_string());
                cx.notify();
                return;
            }
        };
        self.notice = None;
        self.seed_source = Some(SeedSource::World);
        self.seed_label = Some(world.name);
        let seed = world.seed.to_string();
        self.seed
            .update(cx, |field, cx| field.set_value(seed, window, cx));
        if let Some(version) = world.version {
            self.select_version(version, window, cx);
        }
        self.generate(cx);
    }

    /// Keeps the spawn while the Overworld generator is unchanged.
    pub(super) fn load_spawn(&mut self, previous: Option<World>, cx: &mut Context<'_, Self>) {
        let (Some(world), Some(root)) = (self.world, self.root.clone()) else {
            return;
        };
        if previous.is_some_and(|old| old.same_spawn(world)) && self.spawn.is_some() {
            return;
        }
        self.spawn = None;
        let job =
            cx.background_spawn(async move { Renderer::acquire(0)?.spawn(&root, world).await });
        cx.spawn(async move |view, cx| {
            let found = job.await;
            let update = view.update(cx, |lab, cx| lab.spawn_found(world, found, cx));
            update.unwrap_or_else(|error| tracing::debug!(%error, "Seed map closed"));
        })
        .detach();
    }

    fn spawn_found(
        &mut self,
        world: World,
        found: Result<Option<[i32; 2]>, axlauncher_core::desktop::seed_map::InvalidSlice>,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.world.is_some_and(|current| current.same_spawn(world)) {
            return;
        }
        match found {
            Ok(spawn) => self.spawn = spawn,
            Err(error) => tracing::warn!(?error, "Could not locate the world spawn"),
        }
        cx.notify();
    }

    pub(super) fn center_spawn(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(spawn) = self.spawn else {
            return;
        };
        self.remember_jump(self.dimension, spawn);
        self.chrome.dismiss_panels();
        self.clear_selection();
        self.pin = Some(spawn);
        self.pick = super::Pick::Spawn;
        self.center_on(spawn, window, cx);
    }

    /// Quick jump to a visible start, excluding the spawn and slime overlays.
    fn nearest_feature(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let [cx_, cz] = self.camera.center;
        let distance = |at: [i32; 2]| (f64::from(at[0]) - cx_).hypot(f64::from(at[1]) - cz);
        let Some(marker) = self
            .markers()
            .into_iter()
            .filter(|m| super::features::searchable(m.kind))
            .min_by(|a, b| distance(a.at).total_cmp(&distance(b.at)))
        else {
            return;
        };
        self.visit_structure(marker, window, cx);
    }

    /// Moves the view to the linked position when switching between Overworld and Nether.
    pub(super) fn link_dimension(&mut self, from: Dimension, to: Dimension) {
        let back = self
            .linked
            .take()
            .filter(|view| view.target == from && view.converted == self.camera.center);
        if let Some(view) = back {
            self.camera.move_to(view.center);
            self.pin = view.pin;
            return;
        }
        let Some(converted) = linked_position(self.camera.center, from, to) else {
            self.pin = None;
            return;
        };
        self.linked = Some(Linked {
            target: to,
            converted,
            center: self.camera.center,
            pin: self.pin,
        });
        self.camera.move_to(converted);
        self.pin = self.pin.and_then(|pin| {
            linked_position(pin.map(f64::from), from, to).map(|at| at.map(|v| v as i32))
        });
    }

    pub(super) fn key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.platform {
            return;
        }
        if modifiers.alt {
            self.visit_key(event, window, cx);
            return;
        }
        let pan = self.key_pan();
        let [x, z] = self.camera.center;
        let center = self.camera.bounds.center();
        match event.keystroke.key.as_str() {
            "left" => self.pan_to([x - pan, z], window, cx),
            "right" => self.pan_to([x + pan, z], window, cx),
            "up" => self.pan_to([x, z - pan], window, cx),
            "down" => self.pan_to([x, z + pan], window, cx),
            "+" | "=" => self.zoom(center, 2., window, cx),
            "-" => self.zoom(center, 0.5, window, cx),
            "f" if !event.is_held => self.chrome.expanded = !self.chrome.expanded,
            "n" if !event.is_held && modifiers.shift => self.nearest_feature(window, cx),
            "n" if !event.is_held => self.toggle_nearby(window, cx),
            _ => return,
        }
        cx.notify();
        cx.stop_propagation();
    }

    fn key_pan(&self) -> f64 {
        let side = self
            .camera
            .bounds
            .size
            .width
            .min(self.camera.bounds.size.height);
        (f64::from(f32::from(side)) * self.camera.scale * KEY_PAN_FRACTION).max(MIN_KEY_PAN)
    }

    fn pan_to(&mut self, at: [f64; 2], window: &mut Window, cx: &mut Context<'_, Self>) {
        self.motion = None;
        self.camera.move_to(at);
        self.sync_center(window, cx);
        self.refresh(cx);
    }

    pub(super) fn clear_selection(&mut self) {
        self.pin = None;
        self.drafting = false;
        self.details = None;
        self.part_focus = None;
        self.pick = super::Pick::Point;
    }

    /// A linked pin survives a dimension change as a point, never as the old structure.
    pub(super) fn reconcile_selection(&mut self, world: World) {
        let same_generator = self.world.is_some_and(|old| old.same_ores(world));
        if same_generator
            && self
                .selected_marker()
                .is_some_and(|m| !self.layers.contains(m.kind))
        {
            self.clear_selection();
        }
        if same_generator {
            return;
        }
        self.chrome.nearby.close();
        if !self.world.is_some_and(|old| old.same_spawn(world)) {
            self.linked = None;
            self.visits = super::visits::Visits::default();
        }
        let point = self
            .pin
            .filter(|_| self.world.is_some_and(|old| old.same_seed(world)));
        self.clear_selection();
        self.pin = point;
        self.close_analysis();
        self.stop_measuring();
    }

    /// Let text fields and popovers handle Escape first. Only dismiss the top map surface.
    pub(super) fn dismiss_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if event.keystroke.key != "escape" || event.is_held || self.underground_mode() {
            return;
        }
        if self.chrome.layers_open || self.chrome.settings_open || self.chrome.nearby.open {
            self.chrome.dismiss_panels();
        } else if self.drafting {
            self.drafting = false;
        } else if self.chrome.measuring {
            self.stop_measuring();
        } else if self.pin.is_some() || self.details.is_some() {
            self.clear_selection();
        } else if self.area.selected.is_some() {
            self.close_analysis();
        } else if self.chrome.expanded {
            self.chrome.expanded = false;
        } else {
            return;
        }
        window.focus(&self.focus, cx);
        cx.stop_propagation();
        cx.notify();
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/lab/src/seed_map/navigation/tools.rs"]
mod tests;
