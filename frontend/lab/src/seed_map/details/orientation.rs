// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The preview's world axes follow the image that is actually on screen.

use super::{
    Inspector,
    projection::{Orbit, PinHit, WIDTH, axes},
};
use crate::{i18n::tr, seed_map::markers::disc};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, FontWeight, PathBuilder, Pixels, Point, Role, Window, canvas, div, kit::Size,
    point, px, rgb, rgba,
};

/// Inset in logical pixels for the structure preview orientation axes.
const MARGIN: f32 = 6.;
const TIP: f32 = 16.;
const SIDE: f32 = 68.;
const RADIUS: f32 = (SIDE - TIP) / 2. - 3.;
const AXES: [(&str, u32); 3] = [("X", 0xFF858D), ("Y", 0x81E6A3), ("Z", 0x81BCFF)];

#[derive(Clone, Copy)]
struct Axis {
    label: &'static str,
    color: u32,
    tip: Point<Pixels>,
    depth: f32,
}

fn project(orbit: Orbit) -> [Axis; 3] {
    let view = axes([orbit.yaw, orbit.pitch]);
    let mut result = std::array::from_fn(|i| {
        let (label, color) = AXES[i];
        let [x, y, depth] = view[i];
        Axis {
            label,
            color,
            tip: point(px(x * RADIUS), px(y * RADIUS)),
            depth,
        }
    });
    result.sort_by(|a, b| a.depth.total_cmp(&b.depth));
    result
}

/// A tip seen end-on collapses into the origin. If two tips coincide, keep
/// the nearer label and let the colored stems describe the remaining axes.
fn labels(axes: &[Axis; 3]) -> [bool; 3] {
    let length = |p: Point<Pixels>| f32::from(p.x).hypot(f32::from(p.y));
    let mut shown = [false; 3];
    for i in (0..3).rev() {
        let tip = axes[i].tip;
        shown[i] = length(tip) >= TIP * 0.6
            && (i + 1..3).all(|j| !shown[j] || length(tip - axes[j].tip) >= TIP);
    }
    shown
}

/// Fade in screen space so turning the model cannot bury a clickable pin
/// beneath the indicator. No delayed animation follows a drag.
fn clearance(hits: &[PinHit], size: Size<Pixels>) -> f32 {
    let [w, h] = [size.width, size.height].map(f32::from);
    let scale = w / WIDTH as f32;
    let inset = MARGIN + SIDE / 2.;
    let distance = |hit: &PinHit| {
        let [x, y] = hit.center.map(|v| v * scale);
        (w - inset - x).hypot(h - inset - y)
    };
    let nearest = hits.iter().map(distance).fold(f32::INFINITY, f32::min);
    ((nearest - SIDE / 2. - 10. * scale) / 16.).clamp(0., 1.)
}

fn stems(axes: &[Axis; 3], center: Point<Pixels>, window: &mut Window) {
    for axis in axes {
        let mut path = PathBuilder::stroke(px(2.));
        path.move_to(center);
        path.line_to(center + axis.tip);
        if let Ok(line) = path.build() {
            window.paint_path(line, rgb(axis.color));
        }
    }
    disc(window, center, 3., rgb(0xF3F4FA));
}

fn badge(axis: Axis) -> AnyElement {
    let inset = px((SIDE - TIP) / 2.);
    div()
        .absolute()
        .left(inset + axis.tip.x)
        .top(inset + axis.tip.y)
        .size(px(TIP))
        .rounded_full()
        .bg(rgb(axis.color))
        .text_color(rgb(0x141923))
        .text_size(px(11.))
        .font_weight(FontWeight::BOLD)
        .line_height(px(TIP))
        .text_center()
        .child(axis.label)
        .into_any_element()
}

impl Inspector {
    pub(super) fn world_axes(&self, cx: &App) -> Option<AnyElement> {
        let frame = self.frame.as_ref().filter(|frame| !frame.orbit.plan)?;
        let size = self.preview.get().size;
        let opacity = clearance(&frame.hits, size);
        if opacity == 0. {
            return None;
        }
        let axes = project(frame.orbit);
        let shown = labels(&axes);
        let tips = (0..3).filter(|&i| shown[i]).map(|i| badge(axes[i]));
        let arms = canvas(
            |_, _, _| {},
            move |bounds, (), window, _| stems(&axes, bounds.center(), window),
        )
        .absolute()
        .size_full();
        Some(
            div()
                .id("structure-world-axes")
                .debug_selector(|| "structure-world-axes".into())
                .role(Role::Image)
                .aria_label(tr(cx, "seed-map.preview.axes"))
                .absolute()
                .bottom(px(MARGIN))
                .right(px(MARGIN))
                .size(px(SIDE))
                .rounded_full()
                .bg(rgba(0x101522B0))
                .opacity(opacity)
                .child(arms)
                .children(tips)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/lab/src/seed_map/details/orientation.rs"]
mod tests;
