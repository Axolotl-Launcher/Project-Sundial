// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Camera coordinates stay in double precision even at the world border.

use super::SeedMap;
use axlauncher_core::desktop::seed_map::{Region, TILE_SIZE, WORLD_LIMIT};
use axlauncher_ui::{
    App, Bounds, Context, DispatchPhase, Entity, InputState, MouseMoveEvent, Pixels, Point, Window,
    point, px, size,
};

pub(super) const MIN_SCALE: f64 = 1. / 16.;
pub(super) const MAX_SCALE: f64 = 256.;

#[derive(Clone, Copy)]
pub(super) struct Camera {
    pub center: [f64; 2],
    pub scale: f64,
    pub bounds: Bounds<Pixels>,
    pub density: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            center: [0.; 2],
            scale: 4.,
            bounds: Bounds::default(),
            density: 1.,
        }
    }
}

impl Camera {
    pub fn level(self) -> i32 {
        let step = self.scale / f64::from(self.density);
        let area = f64::from(f32::from(self.bounds.size.width))
            * f64::from(f32::from(self.bounds.size.height));
        let min_span = self.scale * (area / 128.).sqrt();
        [1, 4, 16, 64, 256]
            .into_iter()
            .find(|&level| {
                f64::from(level) >= step / 2. && f64::from(level * TILE_SIZE) >= min_span
            })
            .unwrap_or(256)
    }

    pub fn world(self, position: Point<Pixels>) -> [f64; 2] {
        let delta = position - self.bounds.center();
        [
            self.center[0] + f64::from(f32::from(delta.x)) * self.scale,
            self.center[1] + f64::from(f32::from(delta.y)) * self.scale,
        ]
    }

    pub fn screen(self, [x, z]: [i32; 2]) -> Point<Pixels> {
        self.bounds.center()
            + point(
                px(((f64::from(x) - self.center[0]) / self.scale) as f32),
                px(((f64::from(z) - self.center[1]) / self.scale) as f32),
            )
    }

    pub fn tile_bounds(self, key: Region) -> Bounds<Pixels> {
        let span = key.scale * TILE_SIZE;
        let snap =
            |p: Point<Pixels>| p.map(|v| px((f32::from(v) * self.density).round() / self.density));
        let a = snap(self.screen([key.x, key.z]));
        let b = snap(self.screen([key.x + span, key.z + span]));
        Bounds::new(a, size(b.x - a.x, b.y - a.y))
    }

    pub fn move_to(&mut self, center: [f64; 2]) {
        let limit = f64::from(WORLD_LIMIT);
        self.center = center.map(|v| v.clamp(-limit, limit));
    }

    pub fn zoom(&mut self, anchor: Point<Pixels>, factor: f64) {
        self.zoom_to(anchor, self.scale / factor);
    }

    pub(super) fn zoom_to(&mut self, anchor: Point<Pixels>, scale: f64) {
        let [x, z] = self.world(anchor);
        let old = self.scale;
        self.scale = scale.clamp(MIN_SCALE, MAX_SCALE);
        let ratio = self.scale / old;
        self.move_to([
            x + (self.center[0] - x) * ratio,
            z + (self.center[1] - z) * ratio,
        ]);
    }

    pub fn visible(self, padding: i32) -> Vec<Region> {
        let scale = self.level();
        let [left, top] = self.world(self.bounds.origin);
        let [right, bottom] = self.world(self.bounds.bottom_right());
        if right <= left || bottom <= top {
            return vec![];
        }
        let span = scale * TILE_SIZE;
        let range = |min: f64, max: f64| {
            let lo = ((min.floor() as i32).div_euclid(span) - padding)
                .max((-WORLD_LIMIT).div_euclid(span));
            let hi = (((max.ceil() as i32) - 1).div_euclid(span) + padding)
                .min(WORLD_LIMIT.div_euclid(span));
            lo..=hi
        };
        let mut cells = Vec::new();
        for col in range(left, right) {
            cells.extend(range(top, bottom).map(|row| Region {
                x: col * span,
                z: row * span,
                scale,
                preview: false,
            }));
        }
        cells.sort_by_cached_key(|key| {
            let dx = f64::from(key.x + span / 2) - self.center[0];
            let dz = f64::from(key.z + span / 2) - self.center[1];
            (dx * dx + dz * dz) as u64
        });
        cells
    }
}
impl SeedMap {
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

    pub(super) fn sync_center(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.destination = None;
        self.set_coordinates(self.camera.center.map(|n| n.round() as i32), window, cx);
    }
}

fn write_axis(input: &Entity<InputState>, value: i32, window: &mut Window, cx: &mut App) {
    let text = value.to_string();
    if input.read(cx).value().as_ref() != text {
        input.update(cx, |field, cx| field.set_value(text, window, cx));
    }
}

pub(super) fn capture_motion(
    area: Bounds<Pixels>,
    window: &mut Window,
    drag: impl Fn(&MouseMoveEvent, &mut Window, &mut App) + 'static,
) {
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture && !area.contains(&event.position) {
            drag(event, window, cx);
        }
    });
}
