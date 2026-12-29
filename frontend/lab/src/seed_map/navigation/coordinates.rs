// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Only an explicit Go or Enter applies the coordinate draft to the current camera.

#[path = "coordinates/parse.rs"]
mod parse;

use super::{Dimension, InvalidSlice, SeedMap, World};
use crate::i18n::tr;
use axlauncher_ui::{
    App, AppContext, Context, Entity, InputEvent, InputState, NotificationType, Window, WindowExt,
    kit::base::input::InputEditsEvent, quiet_toast,
};

impl SeedMap {
    pub(super) fn seed_field(
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<InputState> {
        let input = cx.new(|cx| InputState::new(window, cx).default_value("10292992"));
        cx.subscribe(&input, Self::seed_event).detach();
        input
    }

    fn seed_event(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::PressEnter { .. }) {
            self.generate(cx);
        }
    }

    pub(super) fn coordinate_field(
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<InputState> {
        let input = cx.new(|cx| InputState::new(window, cx).default_value("0"));
        cx.subscribe_in(&input, window, Self::coordinate_event)
            .detach();
        cx.subscribe_in(&input, window, Self::coordinate_edit)
            .detach();
        input
    }

    fn coordinate_event(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::PressEnter { .. }) {
            self.go_to_coordinates(window, cx);
        }
    }

    fn coordinate_edit(
        &mut self,
        input: &Entity<InputState>,
        event: &InputEditsEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let [(edit, snapshot)] = event.edits() else {
            return;
        };
        let bytes = edit.new_end_byte.saturating_sub(edit.start_byte);
        // A single keystroke should never split a position while it is being typed.
        if !(3..=512).contains(&bytes) {
            return;
        }
        let added = snapshot
            .slice(edit.start_byte..edit.new_end_byte)
            .to_string();
        let Some(target) = parse::pasted(&added) else {
            return;
        };
        // The user can already have made a second edit by the time GPUI delivers this one.
        if snapshot != input.read(cx).value().as_ref() {
            return;
        }
        self.destination = target.dimension;
        self.set_coordinates(target.at, window, cx);
        cx.notify();
    }

    pub(super) fn set_coordinates(
        &self,
        at: [i32; 2],
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        for (input, value) in self.coordinates.iter().zip(at) {
            write_axis(input, value, window, cx);
        }
    }

    pub(super) fn request(&self, cx: &App) -> Result<(World, [i32; 2]), InvalidSlice> {
        let [x, z] = self
            .coordinates
            .each_ref()
            .map(|field| field.read(cx).value());
        let position = parse::fields(&x, &z).ok_or(InvalidSlice::Coordinates)?;
        let dimension = position
            .dimension
            .or(self.destination)
            .unwrap_or(self.dimension);
        let world = self.configured_world(dimension, cx)?;
        Ok((world, position.at))
    }

    pub(super) fn go_to_coordinates(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let (world, at) = match self.request(cx) {
            Ok(target) => target,
            Err(error) => {
                let message = coordinate_error(error, cx);
                window.push_notification(quiet_toast(NotificationType::Warning, message, cx), cx);
                return;
            }
        };
        let same = self.world.is_some_and(|old| old.same_ores(world));
        self.remember_jump(world.dimension(), at);
        if self.world != Some(world) || self.error.is_some() {
            self.dimension = world.dimension();
            self.fit_mode(cx);
            self.activate_world(world, cx);
        }
        self.destination = None;
        self.linked = None;
        self.clear_selection();
        self.stop_measuring();
        self.chrome.layers_open = false;
        self.chrome.settings_open = false;
        self.pin = Some(at);
        window.focus(&self.focus, cx);
        if same {
            self.center_on(at, window, cx);
        } else {
            self.camera.move_to(at.map(f64::from));
            self.sync_center(window, cx);
            self.refresh(cx);
        }
    }
}

fn write_axis(input: &Entity<InputState>, value: i32, window: &mut Window, cx: &mut App) {
    let text = value.to_string();
    if input.read(cx).value().as_ref() != text {
        input.update(cx, |field, cx| field.set_value(text, window, cx));
    }
}

fn coordinate_error(error: InvalidSlice, cx: &App) -> &'static str {
    let key = match error {
        InvalidSlice::Coordinates => "seed-map.coordinate-invalid",
        InvalidSlice::Seed => "seed-map.invalid",
        InvalidSlice::Version => "seed-map.version-unavailable",
        InvalidSlice::Engine(_) => "seed-map.failed",
    };
    tr(cx, key)
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/lab/src/seed_map/navigation/coordinates.rs"]
mod tests;
