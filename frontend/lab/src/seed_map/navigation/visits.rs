// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Navigation history for deliberate jumps. Panning and wheel input never add entries.

use super::{Dimension, Mode, Pick, SeedMap, World, features};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, Context, Disableable, IconName, KeyDownEvent, MouseButton, MouseDownEvent,
    NavigationDirection, Window, h_flex, square_icon_button,
};
use std::collections::VecDeque;

/// Maximum number of map positions in back navigation history.
const MAX_VISITS: usize = 32;

#[derive(Clone, Copy, PartialEq)]
struct Visit {
    world: World,
    center: [f64; 2],
    scale: f64,
    pin: Option<[i32; 2]>,
    pick: Pick,
    focus: Option<usize>,
}

#[derive(Default)]
pub(super) struct Visits {
    back: VecDeque<Visit>,
    forward: Vec<Visit>,
}

impl Visits {
    fn record(&mut self, visit: Visit) {
        self.forward.clear();
        if self.back.back() == Some(&visit) {
            return;
        }
        if self.back.len() == MAX_VISITS {
            self.back.pop_front();
        }
        self.back.push_back(visit);
    }

    fn step(&mut self, direction: NavigationDirection, current: Visit) -> Option<Visit> {
        match direction {
            NavigationDirection::Back => {
                let previous = self.back.pop_back()?;
                self.forward.push(current);
                Some(previous)
            }
            NavigationDirection::Forward => {
                let next = self.forward.pop()?;
                self.back.push_back(current);
                Some(next)
            }
        }
    }
}

impl SeedMap {
    fn current_view(&self) -> Option<Visit> {
        Some(Visit {
            world: self.world?,
            center: self.intended_center(),
            scale: self.camera.scale,
            pin: self.pin,
            pick: self.pick,
            focus: self.part_focus,
        })
    }

    pub(super) fn remember_view(&mut self) {
        if let Some(view) = self.current_view() {
            self.visits.record(view);
        }
    }

    pub(super) fn remember_jump(&mut self, dimension: Dimension, at: [i32; 2]) {
        if self.dimension != dimension || self.intended_center() != at.map(f64::from) {
            self.remember_view();
        }
    }

    pub(super) fn has_visits(&self) -> bool {
        !self.underground_mode()
            && (!self.visits.back.is_empty() || !self.visits.forward.is_empty())
    }

    pub(super) fn visit_controls(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        if !self.has_visits() {
            return None;
        }
        let button = |id, icon, key, direction, empty| {
            square_icon_button(id, icon, tr(cx, key), false, cx)
                .disabled(empty)
                .on_click(
                    cx.listener(move |this, _, window, cx| this.revisit(direction, window, cx)),
                )
        };
        Some(
            h_flex()
                .gap_1()
                .child(button(
                    "map-view-back",
                    IconName::ArrowLeft,
                    "seed-map.view-back",
                    NavigationDirection::Back,
                    self.visits.back.is_empty(),
                ))
                .child(button(
                    "map-view-forward",
                    IconName::ArrowRight,
                    "seed-map.view-forward",
                    NavigationDirection::Forward,
                    self.visits.forward.is_empty(),
                ))
                .into_any_element(),
        )
    }

    pub(super) fn visit_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if event.is_held || event.keystroke.modifiers.shift {
            return;
        }
        let direction = match event.keystroke.key.as_str() {
            "left" => NavigationDirection::Back,
            "right" => NavigationDirection::Forward,
            _ => return,
        };
        self.revisit(direction, window, cx);
    }

    pub(super) fn visit_button(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let MouseButton::Navigate(direction) = event.button {
            self.revisit(direction, window, cx);
        }
    }

    fn revisit(
        &mut self,
        direction: NavigationDirection,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.has_visits() || self.drag.is_some() {
            return;
        }
        let Some(current) = self.current_view() else {
            return;
        };
        // Leave mouse navigation to the launcher when there is no corresponding map entry.
        let Some(view) = self.visits.step(direction, current) else {
            return;
        };
        cx.stop_propagation();
        self.motion = None;
        self.linked = None;
        self.destination = None;
        self.chrome.dismiss_panels();
        self.stop_measuring();
        self.clear_selection();
        let switched = self.dimension != view.world.dimension();
        if switched {
            self.dimension = view.world.dimension();
            let world = view
                .world
                .with_terrain(self.terrain, self.contours)
                .with_elevation(self.elevation(self.dimension, cx))
                .with_layers(features::visible(self.layers, self.dimension));
            self.fit_mode(cx);
            self.apply_world(world, cx);
        }
        self.restore_pin(view, window, cx);
        window.focus(&self.focus, cx);
        if !switched && self.camera.scale == view.scale {
            self.pan_center(view.center, window, cx);
        } else {
            self.camera.scale = view.scale;
            self.camera.move_to(view.center);
            self.sync_center(window, cx);
            self.refresh(cx);
        }
    }

    fn restore_pin(&mut self, view: Visit, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(at) = view.pin else {
            return;
        };
        self.pin = Some(at);
        let structures = self.mode == Mode::Structures;
        match (view.pick, view.focus) {
            (Pick::Feature(marker), Some(index))
                if structures && self.layers.contains(marker.kind) =>
            {
                self.select_piece(marker, index, window, cx)
            }
            (Pick::Feature(marker), None) if structures && self.layers.contains(marker.kind) => {
                self.select_marker(marker, window, cx)
            }
            (Pick::Custom(_), _) => {
                self.pick = self
                    .custom_markers()
                    .into_iter()
                    .find(|(_, m)| [m.x, m.z] == at)
                    .map_or(Pick::Point, |(index, _)| Pick::Custom(index));
            }
            (Pick::Ore(hit), _) if self.mode == Mode::Ores && self.filter.includes(hit.kind) => {
                self.select_ore(hit)
            }
            (Pick::Spawn, _) if self.spawn == Some(at) => self.pick = Pick::Spawn,
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/lab/src/seed_map/navigation/visits.rs"]
mod tests;
