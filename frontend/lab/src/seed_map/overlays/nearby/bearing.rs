// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Compass cues stay tied to the search origin. Hovering never moves the map.

use super::{Marker, SeedMap};
use crate::seed_map::{markers::disc, paint::paint_icon};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Bounds, Context, ElementId, Hsla, PathBuilder, Pixels, Point,
    RenderImage, Window, canvas,
    kit::base::{Presence, Transition},
    motion, point, px, rgb, rgba,
};
use std::sync::Arc;

type Screen = Point<Pixels>;

const SECTORS: [&str; 8] = [
    "seed-map.heading.n",
    "seed-map.heading.ne",
    "seed-map.heading.e",
    "seed-map.heading.se",
    "seed-map.heading.s",
    "seed-map.heading.sw",
    "seed-map.heading.w",
    "seed-map.heading.nw",
];

/// On a north-up map +Z points down and +X points right.
#[derive(Clone, Copy)]
pub(super) struct Bearing {
    unit: Screen,
    pub(super) label: &'static str,
}

impl Bearing {
    pub(super) fn between([x, z]: [i32; 2], marker: Marker) -> Self {
        let dx = (marker.at[0] - x) as f32;
        let dz = (marker.at[1] - z) as f32;
        let distance = dx.hypot(dz);
        if distance == 0. {
            return Self {
                unit: Screen::default(),
                label: "seed-map.heading.here",
            };
        }
        let sector = (dx.atan2(-dz) / std::f32::consts::FRAC_PI_4).round() as i32;
        Self {
            unit: point(px(dx / distance), px(dz / distance)),
            label: SECTORS[sector.rem_euclid(8) as usize],
        }
    }

    pub(super) fn compass(self, cx: &App) -> AnyElement {
        let ink = cx.theme().foreground;
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                arrow(window, bounds.center(), self.unit, 7., ink);
            },
        )
        .size_4()
        .flex_shrink_0()
        .into_any_element()
    }
}

fn arrow(window: &mut Window, at: Screen, unit: Screen, radius: f32, color: Hsla) {
    if unit == Screen::default() {
        disc(window, at, radius * 0.55, color);
        return;
    }
    let base = at - unit * (radius * 0.76);
    let side = point(-unit.y, unit.x) * (radius * 0.72);
    let mut head = PathBuilder::fill();
    head.move_to(at + unit * radius);
    head.line_to(base + side);
    head.line_to(at - unit * (radius * 0.32));
    head.line_to(base - side);
    head.close();
    if let Ok(path) = head.build() {
        window.paint_path(path, color);
    }
}

struct Guide {
    origin: Option<Screen>,
    end: Screen,
    outward: Option<Screen>,
}

fn along(a: Pixels, d: Pixels, lo: Pixels, hi: Pixels) -> f32 {
    if d < px(0.) {
        (lo - a) / d
    } else if d > px(0.) {
        (hi - a) / d
    } else {
        f32::INFINITY
    }
}

impl Guide {
    /// Intersect the ray with the free part of the map. If the search origin
    /// has scrolled away, only point at the target, without fabricating a route.
    fn project(area: Bounds<Pixels>, from: Screen, to: Screen) -> Option<Self> {
        if area.size.width < px(96.) || area.size.height < px(64.) {
            return None;
        }
        let inset = area.dilate(px(-21.));
        let origin = inset.contains(&from).then_some(from);
        if inset.contains(&to) {
            return Some(Self {
                origin,
                end: to,
                outward: None,
            });
        }
        let start = origin.unwrap_or_else(|| inset.center());
        let delta = to - start;
        let tx = along(start.x, delta.x, inset.left(), inset.right());
        let ty = along(start.y, delta.y, inset.top(), inset.bottom());
        let distance = f32::from(delta.x).hypot(f32::from(delta.y));
        Some(Self {
            origin,
            end: start + delta * tx.min(ty),
            outward: Some(delta * (1. / distance)),
        })
    }

    fn paint(
        &self,
        window: &mut Window,
        image: Option<Arc<RenderImage>>,
        progress: f32,
        ink: Hsla,
    ) {
        if let Some(start) = self.origin {
            line(window, start, self.end, ink);
        }
        let scale = 0.82 + progress * 0.18;
        let radius = if self.outward.is_some() { 14. } else { 18. } * scale;
        disc(window, self.end, radius + 2., rgba(0x10151DEA));
        disc(window, self.end, radius, ink);
        disc(window, self.end, radius - 2., rgb(0x1C2130));
        if let Some(unit) = self.outward {
            arrow(window, self.end, unit, 9. * scale, rgb(0xFFFFFF).into());
        } else if let Some(image) = image {
            paint_icon(self.end, 24. * scale, image, window);
        }
    }
}

fn line(window: &mut Window, start: Screen, end: Screen, ink: Hsla) {
    if start == end {
        return;
    }
    let rim: Hsla = rgba(0x10151DEA).into();
    for (width, color) in [(5., rim), (2.5, ink)] {
        let mut route = PathBuilder::stroke(px(width));
        route.move_to(start);
        route.line_to(end);
        if let Ok(path) = route.build() {
            window.paint_path(path, color);
        }
    }
    disc(window, start, 6., rim);
    disc(window, start, 4., ink);
}

impl SeedMap {
    pub(in crate::seed_map) fn nearby_guide(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        let state = &self.chrome.nearby;
        let marker = state.preview?;
        let index = state.hits.iter().position(|m| *m == marker)?;
        let mut area = self.annotation_area();
        area.size.width = self.camera.bounds.right() - area.left() - px(self.nearby_inset() + 8.);
        let start = self.camera.screen(state.origin);
        let end = self.camera.screen(marker.at);
        let guide = Guide::project(area, start, end)?;
        let image = self.icons.poi(marker, self.is_completed(marker));
        let ink = cx.theme().primary;
        let id = ElementId::from(("map-nearby-guide", index));
        let progress = Presence::new(id, true)
            .transition(Transition::new(motion::SWAP_DURATION).easing(motion::DECELERATE_MID))
            .sample(window, cx)
            .progress;
        Some(
            canvas(
                |_, _, _| {},
                move |_, (), window, _| {
                    guide.paint(window, image, progress, ink);
                },
            )
            .absolute()
            .size_full()
            .opacity(0.35 + progress * 0.65)
            .into_any_element(),
        )
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/lab/src/seed_map/overlays/nearby/bearing.rs"]
mod tests;
