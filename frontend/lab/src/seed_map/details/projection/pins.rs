// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The preview, pointer hit testing and keyboard navigation use the same pins.

use super::{HEIGHT, Orbit, Projection, WIDTH};
use axlauncher_core::desktop::seed_map::{
    Layout,
    structure::{Landmark, LandmarkKind, container_anchor},
};
use image::{Rgba, RgbaImage};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::seed_map::details) enum Pins {
    Off,
    Containers,
    Rare,
    Landmarks(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::seed_map::details) enum Target {
    Container(u32),
    Landmark(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::seed_map::details) struct PinHit {
    pub target: Target,
    pub color: u32,
    /// Centre of the painted pixel in preview coordinates.
    pub center: [f32; 2],
    pub selected: bool,
}

impl PinHit {
    pub fn radius(self) -> i64 {
        if self.selected { 10 } else { 5 }
    }

    /// Distance to the centre in the pin's diamond or square coordinates.
    pub fn extent(self, dx: f32, dy: f32) -> f32 {
        match self.target {
            Target::Landmark(_) => dx.abs() + dy.abs(),
            Target::Container(_) => dx.abs().max(dy.abs()),
        }
    }
}

const CONTAINER_COLOR: u32 = 0xffbd28;
const RARE_COLOR: u32 = 0xc790ff;
pub(in crate::seed_map::details) const PIN_BORDER: u32 = 0x0f1214;

#[derive(Clone, Copy)]
pub(super) struct Pin {
    pub target: Target,
    pub at: [i32; 3],
    pub color: u32,
    pub selected: bool,
}

pub(in crate::seed_map::details) fn visible(orbit: Orbit, part: usize, y: Option<i32>) -> bool {
    orbit.focus.is_none_or(|focus| focus == part)
        && orbit.cut.zip(y).is_none_or(|(cut, height)| height <= cut)
}

pub(in crate::seed_map::details) fn landmarks(
    layout: &Layout,
    orbit: Orbit,
) -> impl Iterator<Item = (usize, &Landmark)> {
    layout
        .insight
        .markers()
        .enumerate()
        .filter(move |(_, point)| visible(orbit, point.piece, Some(point.y)))
}

fn landmark_color(kind: LandmarkKind) -> u32 {
    match kind {
        LandmarkKind::Vault => 0xffa54d,
        LandmarkKind::OminousVault => 0x42e1f5,
        LandmarkKind::TrialSpawner | LandmarkKind::Spawner => 0xf580aa,
        LandmarkKind::Chest | LandmarkKind::Barrel | LandmarkKind::UnseededChest => 0xe4ceb7,
        LandmarkKind::Mob | LandmarkKind::ElderGuardian => 0xf49383,
        LandmarkKind::DiamondBlock => 0x4fede4,
        LandmarkKind::LapisBlock => 0x68a3ff,
        LandmarkKind::Tnt => 0xff634a,
        LandmarkKind::GoldBlock => 0xffcb38,
        LandmarkKind::SpongeRoom => 0xe2e374,
    }
}

fn container_pins(layout: &Layout, orbit: Orbit) -> Vec<Pin> {
    let low = layout
        .parts
        .iter()
        .map(|part| part.min[1])
        .min()
        .unwrap_or_default();
    let high = layout
        .parts
        .iter()
        .map(|part| part.max[1])
        .max()
        .unwrap_or_default();
    let mut points: Vec<_> = layout
        .insight
        .containers()
        .filter(|c| orbit.pins != Pins::Rare || c.rare_archaeology())
        .filter_map(|c| {
            let (part, y) = container_anchor(&layout.parts, c);
            visible(orbit, part, y).then_some(Pin {
                target: Target::Container(c.id),
                at: [c.x, y.unwrap_or((low + high) / 2), c.z],
                color: if c.rare_archaeology() {
                    RARE_COLOR
                } else {
                    CONTAINER_COLOR
                },
                selected: orbit.tracked == Some(c.id),
            })
        })
        .collect();
    // Keep the requested block on top even if rare gravel shares its column.
    points.sort_by_key(|point| (point.selected, point.color == RARE_COLOR));
    points
}

impl Projection {
    fn center_block(&self, at: [i32; 3]) -> [f64; 3] {
        std::array::from_fn(|i| f64::from(at[i]) + 0.5 - self.center[i])
    }
}

/// Move the pivot to the block under the pin in both projections. Leave
/// compatible slices, room isolation and the user's view settings alone.
pub(in crate::seed_map::details) fn locate_container(
    layout: &Layout,
    mut orbit: Orbit,
    id: u32,
) -> Option<(Orbit, usize)> {
    let container = layout.insight.containers().find(|c| c.id == id)?;
    let (piece, y) = container_anchor(&layout.parts, container);
    if layout.parts.is_empty() {
        return None;
    }
    orbit.focus = orbit.focus.filter(|&focus| focus == piece);
    if orbit.cut.zip(y).is_some_and(|(cut, height)| height > cut) {
        orbit.cut = None;
    }
    if orbit.pins != Pins::Rare || !container.rare_archaeology() {
        orbit.pins = Pins::Containers;
    }
    orbit.tracked = Some(id);
    let pin = container_pins(layout, orbit)
        .into_iter()
        .find(|pin| pin.selected)?;
    orbit.pan = [0.; 3];
    let projection = Projection::new(layout, orbit);
    orbit.pan = projection.center_block(pin.at);
    Some((orbit, piece))
}

pub(super) fn pins(layout: &Layout, orbit: Orbit) -> Vec<Pin> {
    match orbit.pins {
        Pins::Off => Vec::new(),
        Pins::Containers | Pins::Rare => container_pins(layout, orbit),
        Pins::Landmarks(active) => {
            let mut points: Vec<_> = landmarks(layout, orbit)
                .map(|(id, m)| Pin {
                    target: Target::Landmark(id),
                    at: [m.x, m.y, m.z],
                    color: landmark_color(m.kind),
                    selected: active == id,
                })
                .collect();
            if !points.iter().any(|pin| pin.selected)
                && let Some(first) = points.first_mut()
            {
                first.selected = true;
            }
            points.sort_by_key(|pin| pin.selected);
            points
        }
    }
}

fn screen(projection: &Projection, pin: Pin) -> [f32; 2] {
    let [x, y, _] = projection.project_offset(pin.at, 0.5);
    [x, y]
}

const REACH: f32 = 11.;

/// Use the exact positions from the displayed frame while a newer view renders.
pub(in crate::seed_map::details) fn pin_at(hits: &[PinHit], at: [f32; 2]) -> Option<PinHit> {
    let distance = |hit: &PinHit| {
        let [x, y] = hit.center;
        let dx = x - at[0];
        let dy = y - at[1];
        if hit.selected && hit.extent(dx, dy) <= hit.radius() as f32 {
            0.
        } else {
            dx.hypot(dy)
        }
    };
    hits.iter()
        .rev()
        .map(|hit| (hit, distance(hit)))
        .filter(|(_, distance)| *distance <= REACH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(hit, _)| *hit)
}

pub(super) fn paint(pixels: &mut RgbaImage, projection: &Projection, pin: Pin) -> PinHit {
    let [x, y] = screen(projection, pin);
    let (cx, cy) = (x.round() as i64, y.round() as i64);
    let hit = PinHit {
        target: pin.target,
        color: pin.color,
        center: [x, y].map(|value| value.round() + 0.5),
        selected: pin.selected,
    };
    let radius = hit.radius();
    let offsets = (-radius..=radius).flat_map(|dy| (-radius..=radius).map(move |dx| (dx, dy)));
    for (dx, dy) in offsets {
        let distance = match pin.target {
            Target::Landmark(_) => dx.abs() + dy.abs(),
            Target::Container(_) => dx.abs().max(dy.abs()),
        };
        let (x, y) = (cx + dx, cy + dy);
        if distance > radius
            || !(0..i64::from(WIDTH)).contains(&x)
            || !(0..i64::from(HEIGHT)).contains(&y)
        {
            continue;
        }
        let color = if pin.selected && distance >= radius - 1 {
            0xffffff
        } else if distance >= radius - i64::from(pin.selected) * 3 {
            PIN_BORDER
        } else {
            pin.color
        };
        pixels.put_pixel(x as u32, y as u32, Rgba((color | 0xff000000).to_le_bytes()));
    }
    hit
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/lab/src/seed_map/details/projection/pins.rs"]
mod tests;
