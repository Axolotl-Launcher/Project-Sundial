// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Pick, SeedMap};
use axlauncher_core::desktop::seed_map::Marker;
use axlauncher_ui::{
    Bounds, Hsla, PathBuilder, Pixels, Point, Window, fill, outline, point, px, rgb, rgba, size,
};
use std::collections::HashSet;

const COMPLETED_FILL: u32 = 0x1BD96A;
/// The original map enlarges POI icons by half when closer than 4 blocks per pixel.
pub(super) fn icon_scale(scale: f64) -> f32 {
    if scale < 4. { 1.5 } else { 1. }
}

impl SeedMap {
    /// Positions are exact at every resolution. During a zoom, reuse known
    /// starts only until their target tile supplies its own (possibly empty) list.
    pub(super) fn cached_markers(&self, margin: Pixels) -> impl Iterator<Item = Marker> + '_ {
        let level = self.camera.level();
        let pending = self.motion.is_some() || self.tiles.loading();
        let bounds = self.camera.bounds.dilate(margin);
        let mut regions = self
            .tiles
            .iter()
            .filter(|(key, tile)| {
                !key.preview && !tile.markers.is_empty() && (key.scale == level || pending)
            })
            .filter(|(key, _)| self.camera.tile_bounds(**key).intersects(&bounds))
            .collect::<Vec<_>>();
        regions.sort_unstable_by_key(|(key, _)| (key.scale != level, key.scale, key.x, key.z));
        let mut reused = HashSet::new();
        regions
            .into_iter()
            .flat_map(|(key, tile)| tile.markers.iter().map(move |&marker| (key.scale, marker)))
            .filter(move |(_, marker)| bounds.contains(&self.camera.screen(marker.at)))
            .filter(move |(scale, marker)| {
                *scale == level
                    || (level <= marker.kind.max_scale()
                        && !self.tiles.markers_ready(marker.at, level)
                        && reused.insert(*marker))
            })
            .map(|(_, marker)| marker)
    }

    /// Keep a selected start visible during tile changes and at coarser zoom levels.
    pub(super) fn markers(&self) -> Vec<Marker> {
        let selected = self.selected_marker();
        let margin = px(28.);
        let padded = self.camera.bounds.dilate(margin);
        self.cached_markers(margin)
            .filter(|marker| Some(*marker) != selected)
            .chain(selected.filter(|marker| padded.contains(&self.camera.screen(marker.at))))
            .collect()
    }

    pub(super) fn selected_marker(&self) -> Option<Marker> {
        match self.pick {
            Pick::Feature(marker) if self.pin == Some(marker.at) => Some(marker),
            _ => None,
        }
    }
}
pub(super) fn disc(
    window: &mut Window,
    center: Point<Pixels>,
    radius: f32,
    color: impl Into<Hsla>,
) {
    let rect = Bounds::centered_at(center, size(px(radius * 2.), px(radius * 2.)));
    window.paint_quad(fill(rect, color.into()).corner_radii(px(radius)));
}

pub(super) fn ring(window: &mut Window, center: Point<Pixels>, radius: f32) {
    let rect = Bounds::centered_at(center, size(px(radius * 2.), px(radius * 2.)));
    window.paint_quad(
        outline(rect, rgb(0xFFFFFF), axlauncher_ui::BorderStyle::default())
            .corner_radii(px(radius))
            .border_widths(px(2.)),
    );
}

/// The visited badge: a green disc with a dark rim and a white check.
pub(super) fn completion_badge(window: &mut Window, center: Point<Pixels>) {
    disc(window, center, 8., rgba(0x0F1214E6));
    disc(window, center, 7., rgb(COMPLETED_FILL));
    let mut path = PathBuilder::stroke(px(1.75));
    path.move_to(center + point(px(-3.), px(0.)));
    path.line_to(center + point(px(-0.5), px(2.5)));
    path.line_to(center + point(px(3.5), px(-2.5)));
    if let Ok(check) = path.build() {
        window.paint_path(check, rgb(0xFFFFFF));
    }
}
