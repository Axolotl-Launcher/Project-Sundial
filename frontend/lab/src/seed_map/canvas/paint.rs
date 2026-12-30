// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Canvas painting in the original order: tiles, grid, structures, layouts, spawn, ruler, area.

use super::{
    Camera, SeedMap,
    journal::completed_key,
    markers::{completion_badge, disc, icon_scale, ring},
    sharp,
};
use axlauncher_core::desktop::{
    seed_history::Completed,
    seed_map::{Feature, Marker, Region},
};
use axlauncher_ui::{
    App, Bounds, Corners, PathBuilder, Pixels, Point, RenderImage, SurfaceLevels, Window, fill,
    point, px, rgb, rgba, size,
};
use std::sync::Arc;

/// The checkerboard behind unloaded tiles uses 32 px squares.
const CHECKER: f32 = 32.;
const SLIME_FILL: u32 = 0x83B735;
const SLIME_STROKE: u32 = 0x0F1214DB;
const RULER: u32 = 0xF2B84B;

const AREA_FILL: u32 = 0x9333EA33;
const AREA_STROKE: u32 = 0x6B21A8;

impl SeedMap {
    pub(super) fn paint(&self, window: &mut Window, cx: &App) {
        self.paint_ground(self.camera, true, window, cx);
        self.paint_marks(window);
    }

    pub(super) fn paint_ground(
        &self,
        camera: Camera,
        checker: bool,
        window: &mut Window,
        cx: &App,
    ) {
        if checker {
            paint_checker(camera, window, cx);
        }
        self.paint_tiles(camera, window);
    }

    pub(super) fn paint_marks(&self, window: &mut Window) {
        let camera = self.camera;
        let markers = self.markers();
        if self.chrome.grid || self.chrome.chunk_grid {
            paint_grid(camera, window);
        }
        if self.surface_mode == super::Mode::Structures {
            self.paint_structures(&markers, window);
        }
        self.paint_ores(window);
        for marker in markers.into_iter().filter(|m| m.kind == Feature::Spawn) {
            self.paint_spawn(marker, window);
        }
        self.paint_ruler(window);
        self.paint_area(window);
    }

    fn paint_structures(&self, markers: &[Marker], window: &mut Window) {
        let done = self.completed_set();
        let drawn = markers
            .iter()
            .copied()
            .filter(|m| m.kind != Feature::Spawn && !self.projected(*m));
        self.paint_layouts(window);
        for marker in drawn {
            self.paint_feature(marker, done, window);
        }
    }

    fn paint_tiles(&self, camera: Camera, window: &mut Window) {
        let mut visible = self
            .tiles
            .iter()
            .filter(|(key, _)| camera.tile_bounds(**key).intersects(&camera.bounds))
            .collect::<Vec<_>>();
        // Retain the previous level underneath the incoming tiles during zoom.
        visible.sort_by_key(|(key, _)| {
            (
                key.scale == camera.level(),
                !key.preview,
                std::cmp::Reverse(key.scale),
            )
        });
        for (&key, tile) in visible {
            let magnification = f64::from(key.scale) * f64::from(camera.density) / camera.scale;
            let factor = sharp::factor(magnification);
            let image = self
                .sharp
                .get(key, factor, &tile.image)
                .map_or((tile.image.clone(), 1), |copy| (copy, factor));
            paint_tile(camera, key, image, window);
        }
    }

    fn paint_feature(&self, marker: Marker, done: &[Completed], window: &mut Window) {
        let center = self.camera.screen(marker.at);
        let selected = self.selected_marker() == Some(marker);
        let completed = done.contains(&completed_key(marker));
        let scale = icon_scale(self.camera.scale);
        if marker.kind == Feature::SlimeChunk {
            paint_slime(window, center, self.camera.scale, selected, completed);
        } else if let Feature::DataPack(index) = marker.kind {
            paint_pack_start(window, center, index, scale, selected);
        } else if let Some(image) = self.icons.poi(marker, completed) {
            paint_poi(window, center, scale, selected, image);
        }
        if completed {
            completion_badge(window, center + point(px(10. * scale), px(-10. * scale)));
        }
    }

    fn paint_spawn(&self, marker: Marker, window: &mut Window) {
        let center = self.camera.screen(marker.at);
        let selected = self.pick == super::Pick::Spawn && self.pin == Some(marker.at);
        let side = if selected { 36. } else { 32. } * icon_scale(self.camera.scale);
        if let Some(image) = self.icons.poi(marker, false) {
            paint_icon(center, side, image, window);
        }
        if selected {
            ring(window, center, side / 2. + 2.);
        }
    }

    fn paint_ruler(&self, window: &mut Window) {
        let segment = self.measurement();
        if let Some([a, b]) = segment.and_then(|points| visible_segment(self.camera, points)) {
            dashed(window, a, b);
        }
        let points = segment
            .as_ref()
            .map_or(self.ruler.as_slice(), |pair| pair.as_slice());
        let visible = self.camera.bounds.dilate(px(4.));
        for at in points
            .iter()
            .map(|&p| self.camera.screen(p))
            .filter(|p| visible.contains(p))
        {
            disc(window, at, 4., rgb(RULER));
        }
    }

    fn paint_area(&self, window: &mut Window) {
        let Some([a, b]) = self.area_corners() else {
            return;
        };
        let rect = Bounds::from_corners(self.camera.screen(a), self.camera.screen(b));
        window.paint_quad(
            fill(rect, rgba(AREA_FILL))
                .border_widths(px(2.))
                .border_color(rgb(AREA_STROKE)),
        );
    }
}

/// Clip before tessellating dashes. A world-spanning ruler can reach nearly a billion
/// screen pixels at the closest zoom.
fn visible_segment(camera: Camera, [a, b]: [[i32; 2]; 2]) -> Option<[Point<Pixels>; 2]> {
    if a == b {
        return None;
    }
    let lo = camera.world(camera.bounds.origin);
    let hi = camera.world(camera.bounds.bottom_right());
    let mut start = 0_f64;
    let mut end = 1_f64;
    let delta = [f64::from(b[0] - a[0]), f64::from(b[1] - a[1])];
    for axis in 0..2 {
        let origin = f64::from(a[axis]);
        if delta[axis] == 0. {
            (lo[axis]..=hi[axis]).contains(&origin).then_some(())?;
            continue;
        }
        let l = (lo[axis] - origin) / delta[axis];
        let r = (hi[axis] - origin) / delta[axis];
        start = start.max(l.min(r));
        end = end.min(l.max(r));
    }
    if start >= end {
        return None;
    }
    Some([start, end].map(|t| {
        let offset = |axis: usize| {
            px(
                ((f64::from(a[axis]) + t * delta[axis] - camera.center[axis]) / camera.scale)
                    as f32,
            )
        };
        camera.bounds.center() + point(offset(0), offset(1))
    }))
}

fn dashed(window: &mut Window, a: Point<Pixels>, b: Point<Pixels>) {
    let mut path = PathBuilder::stroke(px(2.)).dash_array(&[px(6.), px(4.)]);
    path.move_to(a);
    path.line_to(b);
    match path.build() {
        Ok(line) => window.paint_path(line, rgb(RULER)),
        Err(error) => tracing::debug!(%error, "Ruler path failed"),
    }
}

fn paint_slime(
    window: &mut Window,
    center: Point<Pixels>,
    scale: f64,
    selected: bool,
    completed: bool,
) {
    let side = (16. / scale).clamp(5., 14.) as f32;
    let rect = Bounds::centered_at(center, size(px(side), px(side)));
    let (stroke, width) = if selected {
        (rgb(0xFFFFFF), 3.)
    } else {
        (rgba(SLIME_STROKE), 2.)
    };
    let alpha = if completed { 0.48 } else { 1. };
    window.paint_quad(
        fill(rect, rgb(SLIME_FILL).opacity(alpha))
            .border_widths(px(width))
            .border_color(stroke),
    );
}

fn paint_poi(
    window: &mut Window,
    center: Point<Pixels>,
    scale: f32,
    selected: bool,
    image: Arc<RenderImage>,
) {
    let side = if selected { 32. } else { 28. } * scale;
    paint_icon(center, side, image, window);
    if selected {
        ring(window, center, side / 2. + 2.);
    }
}

fn paint_checker(camera: Camera, window: &mut Window, cx: &App) {
    let surfaces = SurfaceLevels::current(cx);
    let bounds = camera.bounds;
    window.paint_quad(fill(bounds, surfaces.card));
    let columns = (f32::from(bounds.size.width) / CHECKER).ceil() as i32;
    let rows = (f32::from(bounds.size.height) / CHECKER).ceil() as i32;
    for row in 0..rows {
        for column in (row % 2..columns).step_by(2) {
            let origin =
                bounds.origin + point(px(column as f32 * CHECKER), px(row as f32 * CHECKER));
            let square = Bounds::new(origin, size(px(CHECKER), px(CHECKER))).intersect(&bounds);
            window.paint_quad(fill(square, surfaces.raised));
        }
    }
}

fn paint_tile(
    camera: Camera,
    key: Region,
    (image, factor): (Arc<RenderImage>, u32),
    window: &mut Window,
) {
    let rect = camera.tile_bounds(key);
    let texels = key.side() as f32 * factor as f32;
    let pad = rect.size.width / texels;
    let padded = rect.dilate(pad);
    if let Err(error) = window.paint_image(rect, padded, Corners::default(), image, 0, false) {
        tracing::warn!(%error, "Could not paint seed map tile");
    }
}

/// Icons carry a baked drop shadow, so their image extends past the nominal icon side.
pub(super) fn paint_icon(
    center: Point<Pixels>,
    side: f32,
    image: Arc<RenderImage>,
    window: &mut Window,
) {
    let full = side * super::icons::SHADOW_FRAME;
    let rect = Bounds::centered_at(center, size(px(full), px(full)));
    if let Err(error) = window.paint_image(rect, rect, Corners::default(), image, 0, false) {
        tracing::warn!(%error, "Could not paint POI");
    }
}

/// Every second line survives the transition to the next coarser grid.
fn grid_step(scale: f64) -> i32 {
    16 * (scale.ceil() as u32).max(1).next_power_of_two() as i32
}

fn grid_opacity(at: i32, step: i32, scale: f64) -> f32 {
    if at.rem_euclid(2 * step) == 0 {
        return 1.;
    }
    ((f64::from(step) / scale - 16.) / 8.).clamp(0., 1.) as f32
}

fn paint_grid(camera: Camera, window: &mut Window) {
    let step = grid_step(camera.scale);
    let [left, top] = camera
        .world(camera.bounds.origin)
        .map(|v| (v.floor() as i32).div_euclid(step) * step);
    let [right, bottom] = camera
        .world(camera.bounds.bottom_right())
        .map(|v| v.ceil() as i32);
    let ink = |at| rgba(0xFFFFFF3D).opacity(grid_opacity(at, step, camera.scale));
    for x in (left..=right).step_by(step as usize) {
        let origin = point(camera.screen([x, 0]).x, camera.bounds.top());
        window.paint_quad(fill(
            Bounds::new(origin, size(px(1.), camera.bounds.size.height)),
            ink(x),
        ));
    }
    for z in (top..=bottom).step_by(step as usize) {
        let origin = point(camera.bounds.left(), camera.screen([0, z]).y);
        window.paint_quad(fill(
            Bounds::new(origin, size(camera.bounds.size.width, px(1.))),
            ink(z),
        ));
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/lab/src/seed_map/canvas/paint.rs"]
mod tests;

fn paint_pack_start(
    window: &mut Window,
    center: Point<Pixels>,
    index: u16,
    scale: f32,
    selected: bool,
) {
    let palette = super::journal::MARKER_COLORS;
    let color = palette[usize::from(index) % palette.len()];
    let radius = if selected { 12. } else { 9. } * scale;
    disc(window, center, radius + 1., rgb(0x1C2130));
    disc(window, center, radius - 1., rgb(color));
    disc(window, center, radius * 0.42, rgb(0x1C2130));
    ring(window, center, if selected { radius + 3. } else { radius });
}
