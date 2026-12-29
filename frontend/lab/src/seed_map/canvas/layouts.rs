// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Close-up structure layouts: piece footprints drawn on the map and labelled badges.

#[path = "layouts/badges.rs"]
mod badges;

use super::{Camera, Mode, SeedMap, features};
use axlauncher_core::desktop::seed_map::{Feature, Marker, Part, QueryError, Renderer, World};
use axlauncher_ui::{
    App, AppContext, Bounds, Context, Pixels, SharedString, Window, fill, px, rgb,
};
use std::collections::{HashMap, HashSet};

/// Layouts appear at 2 blocks per pixel or closer, like the original map.
pub(super) const LAYOUT_MAX_SCALE: f64 = 2.;
/// Structures this many blocks outside the view still load, so panning reveals them at once.
const LOOKAHEAD: f64 = 256.;
const LAYOUT_LIMIT: usize = 128;
const PIECE: u32 = 0x4F9CFF;
const PIECE_SELECTED: u32 = 0xFF9A3C;
const PIECE_PORTAL: u32 = 0x1BD96A;
/// Keep a single icon until the outline would make a practical target.
const MIN_FOOTPRINT: f32 = 18.;

enum Entry {
    Pending,
    Ready(Footprint),
    Failed,
}

#[derive(Default)]
pub(super) struct MapLayouts {
    entries: HashMap<Marker, Entry>,
    order: Vec<Marker>,
    titles: HashMap<Marker, SharedString>,
    world: Option<World>,
    loading: Option<axlauncher_ui::Task<()>>,
}

struct Footprint {
    parts: Vec<Part>,
    min: [i32; 2],
    max: [i32; 2],
}

impl Footprint {
    fn new(parts: Vec<Part>) -> Option<Self> {
        let mut min = [i32::MAX; 2];
        let mut max = [i32::MIN; 2];
        for part in parts.iter().filter(|part| !part.is_guide()) {
            min = [min[0].min(part.min[0]), min[1].min(part.min[2])];
            max = [max[0].max(part.max[0] + 1), max[1].max(part.max[2] + 1)];
        }
        (min[0] < max[0] && min[1] < max[1]).then_some(Self { parts, min, max })
    }

    fn screen(&self, camera: Camera) -> Bounds<Pixels> {
        Bounds::from_corners(camera.screen(self.min), camera.screen(self.max))
    }

    fn large_enough(&self, scale: f64) -> bool {
        let span = (self.max[0] - self.min[0]).max(self.max[1] - self.min[1]);
        f64::from(span) >= scale * f64::from(MIN_FOOTPRINT)
    }

    /// Overlapping pieces are ordered smallest first; a repeat click advances to the next.
    fn next_piece(&self, at: [i32; 2], current: Option<usize>) -> Option<usize> {
        let mut hits = self
            .parts
            .iter()
            .enumerate()
            .filter(|(_, part)| !part.is_guide() && covers(part, at))
            .map(|(index, p)| (index, (p.max[0] - p.min[0] + 1) * (p.max[2] - p.min[2] + 1)))
            .collect::<Vec<_>>();
        hits.sort_by_key(|&(index, area)| (area, index));
        let position = current.and_then(|f| hits.iter().position(|(index, _)| *index == f));
        let next = position.map_or(0, |p| (p + 1) % hits.len().max(1));
        hits.get(next).map(|&(index, _)| index)
    }

    fn paint(&self, camera: Camera, selected: Option<usize>, window: &mut Window) {
        let others = self
            .parts
            .iter()
            .enumerate()
            .filter(|(index, part)| Some(*index) != selected && !part.is_guide());
        for (_, part) in others {
            Self::paint_piece(camera, part, false, window);
        }
        // A roof or the next floor must not cover the active room.
        if let Some(part) = selected
            .and_then(|i| self.parts.get(i))
            .filter(|p| !p.is_guide())
        {
            Self::paint_piece(camera, part, true, window);
        }
    }

    fn paint_piece(camera: Camera, part: &Part, selected: bool, window: &mut Window) {
        let rect = Bounds::from_corners(
            camera.screen([part.min[0], part.min[2]]),
            camera.screen([part.max[0] + 1, part.max[2] + 1]),
        );
        if !rect.intersects(&camera.bounds) {
            return;
        }
        let (color, alpha, line) = piece_style(selected, part.portal);
        window.paint_quad(
            fill(rect, rgb(color).opacity(alpha))
                .border_widths(px(line))
                .border_color(rgb(color)),
        );
    }
}

fn marker_title(marker: Marker, cx: &App) -> SharedString {
    let [x, z] = marker.at;
    let label = features::marker_title(marker, cx);
    format!("{label} · X {x}, Z {z}").into()
}

impl MapLayouts {
    fn ready(&self, marker: Marker) -> Option<&Footprint> {
        match self.entries.get(&marker) {
            Some(Entry::Ready(layout)) => Some(layout),
            _ => None,
        }
    }

    pub(super) fn refresh_titles(&mut self, cx: &App) {
        self.titles.clear();
        self.ensure_titles(cx);
    }

    fn ensure_titles(&mut self, cx: &App) {
        for &marker in &self.order {
            self.titles
                .entry(marker)
                .or_insert_with(|| marker_title(marker, cx));
        }
    }

    fn retain_nearby(&mut self, candidates: &[Marker]) {
        self.order.clear();
        self.order.extend_from_slice(candidates);
        let nearby: HashSet<_> = candidates.iter().copied().collect();
        self.titles.retain(|marker, _| nearby.contains(marker));
        self.entries
            .retain(|marker, entry| nearby.contains(marker) || matches!(entry, Entry::Pending));
    }
}

impl SeedMap {
    fn layouts_visible(&self) -> bool {
        self.surface_mode == Mode::Structures && self.camera.scale <= LAYOUT_MAX_SCALE
    }

    /// Whether a structure is drawn as its layout instead of its icon.
    pub(super) fn projected(&self, marker: Marker) -> bool {
        self.layouts_visible()
            && self
                .layouts
                .ready(marker)
                .is_some_and(|layout| self.show_footprint(marker, layout))
    }

    fn show_footprint(&self, marker: Marker, layout: &Footprint) -> bool {
        self.selected_marker() == Some(marker) || layout.large_enough(self.camera.scale)
    }

    fn layout_candidates(&self) -> Vec<Marker> {
        let margin = px((LOOKAHEAD / self.camera.scale) as f32);
        let [cx, cz] = self.camera.center;
        let mut found = self
            .cached_markers(margin)
            .filter(|m| {
                !matches!(
                    m.kind,
                    Feature::SlimeChunk | Feature::Spawn | Feature::DataPack(_)
                )
            })
            .collect::<Vec<_>>();
        let distance = |m: &Marker| (f64::from(m.at[0]) - cx).hypot(f64::from(m.at[1]) - cz);
        found.sort_by(|a, b| distance(a).total_cmp(&distance(b)).then(a.cmp(b)));
        found.dedup();
        found.truncate(LAYOUT_LIMIT);
        found
    }

    /// Loads one missing layout at a time, nearest to the view centre first.
    pub(super) fn request_layouts(&mut self, cx: &mut Context<'_, Self>) {
        let Some(world) = self.world else {
            return;
        };
        if !self.layouts.world.is_some_and(|old| old.same_ores(world)) {
            self.layouts = MapLayouts {
                world: self.world,
                ..MapLayouts::default()
            };
        }
        if !self.layouts_visible() {
            return;
        }
        let candidates = self.layout_candidates();
        self.layouts.retain_nearby(&candidates);
        self.layouts.ensure_titles(cx);
        self.load_next_layout(cx);
    }

    fn load_next_layout(&mut self, cx: &mut Context<'_, Self>) {
        if self.layouts.loading.is_some() || !self.layouts_visible() {
            return;
        }
        let (Some(world), Some(root)) = (self.world, self.root.clone()) else {
            return;
        };
        let Some(marker) = self
            .layouts
            .order
            .iter()
            .copied()
            .find(|m| !self.layouts.entries.contains_key(m))
        else {
            return;
        };
        self.layouts.entries.insert(marker, Entry::Pending);
        let job = cx.background_spawn(async move {
            Renderer::acquire(0)?.footprints(&root, world, marker).await
        });
        self.layouts.loading = Some(cx.spawn(async move |view, cx| {
            let result = job.await;
            let update = view.update(cx, |lab, cx| lab.layout_loaded(world, marker, result, cx));
            update.unwrap_or_else(|error| tracing::debug!(%error, "Seed map closed"));
        }));
    }

    fn layout_loaded(
        &mut self,
        world: World,
        marker: Marker,
        result: Result<Vec<Part>, QueryError>,
        cx: &mut Context<'_, Self>,
    ) {
        if !self
            .layouts
            .world
            .is_some_and(|current| current.same_ores(world))
        {
            return;
        }
        self.layouts.loading = None;
        if !self.layouts.order.contains(&marker) {
            self.layouts.entries.remove(&marker);
            self.load_next_layout(cx);
            return;
        }
        let entry = match result {
            Ok(parts) => Footprint::new(parts).map_or(Entry::Failed, Entry::Ready),
            Err(error) => {
                tracing::debug!(error_kind = error.kind(), "Structure layout unavailable");
                Entry::Failed
            }
        };
        self.layouts.entries.insert(marker, entry);
        cx.notify();
        self.load_next_layout(cx);
    }

    /// Keep paint, label placement and picking on the same center-first candidate list.
    fn ready_layouts(&self) -> impl Iterator<Item = (Marker, &Footprint)> {
        self.layouts.order.iter().copied().filter_map(|marker| {
            let layout = self.layouts.ready(marker)?;
            self.show_footprint(marker, layout)
                .then_some((marker, layout))
        })
    }

    /// Selects the next overlapping piece under the pointer, cycling like the original map.
    pub(super) fn layout_hit(&self, at: [i32; 2]) -> Option<(Marker, usize)> {
        if !self.layouts_visible() {
            return None;
        }
        let focused = self.focused_part();
        let selected = self.selected_marker();
        let active = self.ready_layouts().find(|(m, _)| Some(*m) == selected);
        let rest = self.ready_layouts().filter(|(m, _)| Some(*m) != selected);
        active.into_iter().chain(rest).find_map(|(marker, layout)| {
            let current = focused.filter(|_| selected == Some(marker));
            layout.next_piece(at, current).map(|index| (marker, index))
        })
    }

    pub(super) fn paint_layouts(&self, window: &mut Window) {
        if !self.layouts_visible() {
            return;
        }
        let selected = self.selected_marker();
        let background = self.ready_layouts().filter(|(m, _)| Some(*m) != selected);
        let active = self.ready_layouts().find(|(m, _)| Some(*m) == selected);
        let visible = background
            .chain(active)
            .filter(|(_, layout)| layout.screen(self.camera).intersects(&self.camera.bounds));
        for (marker, layout) in visible {
            let focus = self.focused_part().filter(|_| Some(marker) == selected);
            layout.paint(self.camera, focus, window);
        }
    }
}

fn piece_style(selected: bool, portal: bool) -> (u32, f32, f32) {
    match (selected, portal) {
        (true, _) => (PIECE_SELECTED, 0.35, 2.),
        (false, true) => (PIECE_PORTAL, 0.3, 2.),
        (false, false) => (PIECE, 0.2, 1.),
    }
}

fn covers(part: &axlauncher_core::desktop::seed_map::Part, [x, z]: [i32; 2]) -> bool {
    (part.min[0]..=part.max[0]).contains(&x) && (part.min[2]..=part.max[2]).contains(&z)
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/lab/src/seed_map/canvas/layouts.rs"]
mod tests;
