// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Direct and indirect projects occupy separate rings around the selected release.

use super::super::graph::Edge;
use axlauncher_ui::{Bounds, Pixels, Point, point, px};
use std::{
    collections::{BTreeMap, BTreeSet},
    f32::consts::TAU,
};

pub(super) struct Layout {
    pub positions: BTreeMap<usize, Point<Pixels>>,
    pub edges: Vec<Edge>,
    extent: Point<Pixels>,
}

impl Layout {
    pub fn new(mut edges: Vec<Edge>) -> Self {
        // Group siblings in parent order regardless of network completion order.
        edges.sort_by_key(|e| e.from);
        let mut positions = BTreeMap::from([(0, Point::default())]);
        let direct = edges
            .iter()
            .filter(|e| e.from == 0)
            .map(|e| e.to)
            .collect::<BTreeSet<_>>();
        let radius = (direct.len() as f32 / TAU + 0.1).max(1.15);
        for (i, &index) in direct.iter().enumerate() {
            positions.insert(index, radial(radius, TAU * i as f32 / direct.len() as f32));
        }
        add_children(&mut positions, &edges, radius);
        let mut low = point(px(0.), px(0.));
        let mut high = low;
        for pos in positions.values() {
            low.x = low.x.min(pos.x);
            low.y = low.y.min(pos.y);
            high.x = high.x.max(pos.x);
            high.y = high.y.max(pos.y);
        }
        let extent = (high - low) * 0.5;
        let center = (high + low) * 0.5;
        for pos in positions.values_mut() {
            *pos -= center;
        }
        Self {
            positions,
            edges,
            extent,
        }
    }
}

fn radial(radius: f32, angle: f32) -> Point<Pixels> {
    point(
        px(156. * radius * angle.cos()),
        px(100. * radius * angle.sin()),
    )
}

// Assign each new child the closest free slot to its parent on the outer ellipse.
fn add_children(positions: &mut BTreeMap<usize, Point<Pixels>>, edges: &[Edge], radius: f32) {
    let children = edges
        .iter()
        .map(|e| e.to)
        .filter(|i| !positions.contains_key(i))
        .collect::<BTreeSet<_>>();
    let outer = (radius + 1.15).max(children.len() as f32 / TAU + 0.1);
    let count = (outer * TAU) as usize;
    let mut slots: Vec<_> = (0..count)
        .map(|i| radial(outer, TAU * i as f32 / count as f32))
        .collect();
    for edge in edges {
        if positions.contains_key(&edge.to) {
            continue;
        }
        let parent = positions[&edge.from];
        let nearest = slots
            .iter()
            .enumerate()
            .min_by_key(|(_, pos)| (**pos - parent).magnitude() as u32);
        if let Some((i, _)) = nearest {
            positions.insert(edge.to, slots.swap_remove(i));
        }
    }
}

#[derive(Default)]
pub(super) struct Camera {
    bounds: Bounds<Pixels>,
    drag: Option<Point<Pixels>>,
    offset: Point<Pixels>,
    zoom: Option<f32>,
}

impl Camera {
    pub fn reset(&mut self) {
        self.zoom = None;
        self.offset = Point::default();
        self.drag = None;
    }

    pub fn bounds(&self) -> Bounds<Pixels> {
        self.bounds
    }

    pub fn resize(&mut self, bounds: Bounds<Pixels>) {
        // A drag is anchored to the old viewport in window coordinates.
        self.release();
        self.bounds = bounds;
    }

    pub fn origin(&self) -> Point<Pixels> {
        self.bounds.size.center() + self.offset
    }

    pub fn pan(&mut self, delta: Point<Pixels>) {
        self.offset += delta;
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn grab(&mut self, pointer: Point<Pixels>) {
        self.drag = Some(pointer - self.offset);
    }

    pub fn drag_to(&mut self, pointer: Point<Pixels>) {
        if let Some(origin) = self.drag {
            self.offset = pointer - origin;
        }
    }

    pub fn release(&mut self) {
        self.drag = None;
    }

    pub fn scale(&self, layout: &Layout) -> f32 {
        self.zoom.unwrap_or_else(|| {
            let horizontal = self.bounds.size.width / ((layout.extent.x + px(84.)) * 2.);
            let vertical = (self.bounds.size.height - px(56.)) / ((layout.extent.y + px(32.)) * 2.);
            horizontal.min(vertical).clamp(0.05, 1.)
        })
    }

    pub fn zoom_at(&mut self, layout: &Layout, anchor: Point<Pixels>, factor: f32) {
        let before = self.scale(layout);
        let after = (before * factor).clamp(0.05, 3.);
        let delta = anchor - self.bounds.center();
        self.offset = delta + (self.offset - delta) * (after / before);
        self.zoom = Some(after);
    }

    pub fn zoom_center(&mut self, layout: &Layout, factor: f32) {
        self.zoom_at(layout, self.bounds.center(), factor);
    }
}
