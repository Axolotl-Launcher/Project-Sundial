// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The map, the preview, pointer hit testing and keyboard navigation use the same pins.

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
    Landmarks(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::seed_map::details) enum Target {
    Container(u32),
    Landmark(usize),
}

#[derive(Clone, Copy)]
pub(in crate::seed_map::details) struct Pin {
    pub target: Target,
    pub at: [i32; 3],
    pub color: u32,
    pub selected: bool,
}

impl Pin {
    pub fn map_width(self) -> f32 {
        if self.selected { 10. } else { 6. }
    }
}

fn visible(orbit: Orbit, part: usize, y: Option<i32>) -> bool {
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
        LandmarkKind::Chest | LandmarkKind::Barrel => 0xe4ceb7,
    }
}

pub(in crate::seed_map::details) fn pins(layout: &Layout, orbit: Orbit) -> Vec<Pin> {
    match orbit.pins {
        Pins::Off => Vec::new(),
        Pins::Containers => {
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
            layout
                .insight
                .containers()
                .filter_map(|c| {
                    let (part, y) = container_anchor(&layout.parts, c);
                    visible(orbit, part, y).then_some(Pin {
                        target: Target::Container(c.id),
                        at: [c.x, y.unwrap_or((low + high) / 2), c.z],
                        color: 0xffbd28,
                        selected: false,
                    })
                })
                .collect()
        }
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

pub(in crate::seed_map::details) fn pin_at(
    layout: &Layout,
    orbit: Orbit,
    at: [f32; 2],
) -> Option<Target> {
    if orbit.pins == Pins::Off {
        return None;
    }
    let projection = Projection::new(layout, orbit);
    pins(layout, orbit)
        .into_iter()
        .rev()
        .map(|pin| {
            let [x, y] = screen(&projection, pin);
            (pin.target, (x - at[0]).hypot(y - at[1]))
        })
        .filter(|(_, distance)| *distance <= REACH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(target, _)| target)
}

pub(super) fn paint(pixels: &mut RgbaImage, projection: &Projection, pin: Pin) {
    let [x, y] = screen(projection, pin);
    let (cx, cy) = (x.round() as i64, y.round() as i64);
    let [_, red, green, blue] = pin.color.to_be_bytes();
    let radius: i64 = if pin.selected { 10 } else { 5 };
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
            [255; 4]
        } else if distance >= radius - i64::from(pin.selected) * 3 {
            [20, 18, 15, 255]
        } else {
            [blue, green, red, 255]
        };
        pixels.put_pixel(x as u32, y as u32, Rgba(color));
    }
}
