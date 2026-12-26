// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Free flight: drag to look, WASD to move, Space and Shift to rise and sink, wheel for speed.

use super::{Camera, Fly, Loaded, raster};
use axlauncher_ui::{
    Context, KeyDownEvent, KeyUpEvent, ModifiersChangedEvent, MouseDownEvent, MouseMoveEvent,
    ScrollEvent, Window,
};
use std::collections::HashMap;
use std::time::Instant;

pub(super) const DEFAULT_SPEED: f32 = 8.;
const MIN_SPEED: f32 = 4.;
const MAX_SPEED: f32 = 60.;
/// Each wheel notch scales the speed like the original walk view.
const SPEED_STEP: f32 = 0.85;
/// Radians turned per pixel of pointer travel.
const LOOK: f32 = 0.002;
const PITCH_LIMIT: f32 = 1.55;
const MOVE_KEYS: [&str; 5] = ["w", "a", "s", "d", "space"];
const SHIFT: &str = "shift";
/// The ticker's frame interval while flying.
const FRAME: std::time::Duration = std::time::Duration::from_millis(16);

impl Fly {
    pub(super) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let key = event.keystroke.key.as_str();
        if key == "escape" {
            self.keys.clear();
            self.look = None;
            cx.notify();
            return;
        }
        if let Some(&key) = MOVE_KEYS.iter().find(|candidate| **candidate == key) {
            self.keys.insert(key);
            self.tick = Some(Instant::now());
            self.start_ticker(cx);
            cx.stop_propagation();
        }
    }

    pub(super) fn key_up(
        &mut self,
        event: &KeyUpEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let key = event.keystroke.key.as_str();
        self.keys.retain(|held| *held != key);
        cx.notify();
    }

    pub(super) fn modifiers(
        &mut self,
        event: &ModifiersChangedEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if event.modifiers.shift {
            self.keys.insert(SHIFT);
            self.tick = Some(Instant::now());
            self.start_ticker(cx);
        } else {
            self.keys.remove(SHIFT);
        }
        cx.notify();
    }

    pub(super) fn grab(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.look = Some(event.position);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn turn(
        &mut self,
        event: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(last) = self.look.filter(|_| event.pressed_button.is_some()) else {
            self.look = None;
            return;
        };
        let delta = event.position - last;
        self.camera.yaw -= f32::from(delta.x) * LOOK;
        self.camera.pitch =
            (self.camera.pitch - f32::from(delta.y) * LOOK).clamp(-PITCH_LIMIT, PITCH_LIMIT);
        self.look = Some(event.position);
        self.dirty = true;
        cx.notify();
    }

    pub(super) fn release(&mut self, cx: &mut Context<'_, Self>) {
        self.look = None;
        cx.notify();
    }

    pub(super) fn wheel(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let delta = event.delta.pixel_delta(window.line_height()).y;
        let factor = if f32::from(delta) > 0. {
            1. / SPEED_STEP
        } else {
            SPEED_STEP
        };
        self.speed = (self.speed * factor).clamp(MIN_SPEED, MAX_SPEED).round();
        cx.stop_propagation();
        cx.notify();
    }

    /// Moves the camera for the time since the last frame; returns whether it moved.
    pub(super) fn step(&mut self) -> bool {
        let now = Instant::now();
        let elapsed = self
            .tick
            .map_or(0., |last| now.duration_since(last).as_secs_f32())
            .min(0.1);
        self.tick = Some(now);
        let held = |key: &str| f32::from(u8::from(self.keys.contains(key)));
        let forward = held("w") - held("s");
        let right = held("d") - held("a");
        let vertical = held("space") - held(SHIFT);
        if forward == 0. && right == 0. && vertical == 0. {
            return false;
        }
        let (sy, cy) = self.camera.yaw.sin_cos();
        let mut direction = [
            sy * forward - cy * right,
            vertical,
            cy * forward + sy * right,
        ];
        let length = direction
            .iter()
            .map(|v| v * v)
            .sum::<f32>()
            .sqrt()
            .max(f32::EPSILON);
        direction = direction.map(|v| v / length);
        for (axis, value) in self.camera.at.iter_mut().zip(direction) {
            *axis += f64::from(value * self.speed * elapsed);
        }
        self.dirty = true;
        true
    }

    /// Redraws about sixty times a second while a movement key is held.
    fn start_ticker(&mut self, cx: &mut Context<'_, Self>) {
        if self.ticking {
            return;
        }
        self.ticking = true;
        cx.spawn(async move |view, cx| Self::ticker(view, cx).await)
            .detach();
    }

    fn tick_frame(&mut self, cx: &mut Context<'_, Self>) -> bool {
        self.ticking = self.moving();
        cx.notify();
        self.ticking
    }

    pub(super) fn moving(&self) -> bool {
        !self.keys.is_empty()
    }
}

impl Loaded {
    fn has_face(&self, [x, y, z]: [i32; 3], side: usize, layers: u8) -> bool {
        // The mesh builder emits each (x, z) column together, surface first.
        let faces = &self.faces.faces;
        let start = faces.partition_point(|face| [face.at[0], face.at[2]] < [x, z]);
        faces[start..]
            .iter()
            .take_while(|face| [face.at[0], face.at[2]] == [x, z])
            .any(|face| {
                face.at[1] == y && usize::from(face.side) == side && layers & face.layer.bit() != 0
            })
    }
}

/// Step across entry faces so a ray inside rock skips its hidden interior.
pub(super) fn target(
    camera: Camera,
    chunks: &HashMap<[i32; 2], Loaded>,
    layers: u8,
) -> Option<[i32; 3]> {
    let origin = camera.at;
    let direction = camera.forward().map(f64::from);
    let mut cell = origin.map(|v| v.floor() as i32);
    let step = direction.map(|d| if d > 0. { 1 } else { -1 });
    let mut boundary: [f64; 3] =
        std::array::from_fn(|axis| first_boundary(origin[axis], cell[axis], direction[axis]));
    let delta = direction.map(inverse);
    loop {
        let axis = (0..3).min_by(|a, b| boundary[*a].total_cmp(&boundary[*b]))?;
        let distance = boundary[axis];
        if distance >= f64::from(raster::VIEW_DISTANCE) {
            return None;
        }
        cell[axis] += step[axis];
        boundary[axis] += delta[axis];
        if distance < f64::from(raster::NEAR) {
            continue;
        }
        let chunk = [cell[0], cell[2]].map(|v| v.div_euclid(16) * 16);
        let side = axis * 2 + usize::from(step[axis] < 0);
        if chunks
            .get(&chunk)
            .is_some_and(|loaded| loaded.has_face(cell, side, layers))
        {
            return Some(cell);
        }
    }
}

fn inverse(direction: f64) -> f64 {
    if direction == 0. {
        f64::INFINITY
    } else {
        (1. / direction).abs()
    }
}

/// Ray distance to the first cell border along one axis.
fn first_boundary(origin: f64, cell: i32, direction: f64) -> f64 {
    if direction == 0. {
        return f64::INFINITY;
    }
    let edge = f64::from(cell + i32::from(direction > 0.));
    (edge - origin) / direction
}

impl Fly {
    async fn ticker(view: axlauncher_ui::WeakEntity<Fly>, cx: &mut axlauncher_ui::AsyncApp) {
        let mut going = true;
        while going {
            cx.background_executor().timer(FRAME).await;
            going = view
                .update(cx, |fly, cx| fly.tick_frame(cx))
                .unwrap_or(false);
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/lab/src/seed_map/underground/fly.rs"]
mod tests;
