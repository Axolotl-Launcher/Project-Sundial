// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Edge labels give the visible world range without hovering the map.

use super::{SeedMap, biomes::biome};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{ActiveTheme, AnyElement, App, Div, Label, div, h_flex, point, px};

/// Space for a signed coordinate near the world border.
const LABEL_WIDTH: f32 = 94.;
const CHUNK: f64 = 16.;

/// Evenly spaced world coordinates; `centered` places them in the middle of each band.
pub(super) fn ticks(min: f64, span: f64, count: i32, centered: bool) -> Vec<i64> {
    if count == 1 {
        return vec![(min + span * 0.5).round() as i64];
    }
    let bands = if centered { count } else { count - 1 };
    let offset = if centered { 0.5 } else { 0. };
    (0..count)
        .map(|index| (min + (f64::from(index) + offset) * span / f64::from(bands)).round() as i64)
        .collect()
}

fn x_positions(width: f32, short: bool) -> Vec<i64> {
    if width < LABEL_WIDTH || (short && width < 370.) {
        return Vec::new();
    }
    let inset = if short { 176. } else { 68. };
    let span = (width - inset * 2.).max(0.);
    let count = if span >= 4. * LABEL_WIDTH {
        5
    } else if span >= 2. * LABEL_WIDTH {
        3
    } else {
        1
    };
    ticks(
        f64::from((width - span) / 2.),
        f64::from(span),
        count,
        false,
    )
}

fn z_positions(height: f32, short: bool, bottom: f32) -> Vec<i64> {
    let first = if short { 78_i64 } else { 190_i64 };
    let last = (height - bottom).floor() as i64;
    if last < first {
        return Vec::new();
    }
    let center = ((height / 2.).round() as i64).clamp(first, last);
    let mut marks = ticks(0., f64::from(height), 3, true);
    marks[0] = marks[0].max(first);
    marks[1] = center;
    marks[2] = marks[2].min(last);
    marks
        .into_iter()
        .enumerate()
        .filter_map(|(i, at)| (i == 1 || (at - center).abs() >= 52).then_some(at))
        .collect()
}

fn edge_label(
    id: (&'static str, usize),
    value: f64,
    edge: Div,
    cx: &App,
) -> impl IntoElement + use<> {
    edge.id(id)
        .px_1p5()
        .py_0p5()
        .text_xs()
        .font_weight(axlauncher_ui::FontWeight::BOLD)
        .bg(cx.theme().background.opacity(0.9))
        .border_1()
        .border_color(cx.theme().border)
        .shadow_sm()
        .child(Label::new((value.round() as i64).to_string()))
}

impl SeedMap {
    fn bottom_inset(&self) -> f32 {
        if self.chrome.measuring || self.chrome.expanded {
            152.
        } else if self.show_bottom_bar() {
            96.
        } else {
            24.
        }
    }

    pub(super) fn coordinate_rulers(&self, cx: &App) -> Vec<AnyElement> {
        let camera = self.camera;
        let width = f32::from(camera.bounds.size.width);
        let height = f32::from(camera.bounds.size.height);
        let short = self.short_map();
        let mut labels = Vec::new();
        let loading = self.tiles.loading() || self.mode == super::Mode::Ores;
        let horizontal = x_positions(width, short)
            .into_iter()
            .filter(|_| !(short && self.chrome.nearby.open))
            .filter(|at| !loading || (*at as f32 - width / 2.).abs() > 128.);
        for (i, at) in horizontal.enumerate() {
            let offset = px(at as f32);
            let x = camera.world(camera.bounds.origin + point(offset, px(0.)))[0];
            labels.push(
                h_flex()
                    .absolute()
                    .top_0()
                    .left(offset - px(LABEL_WIDTH / 2.))
                    .w(px(LABEL_WIDTH))
                    .justify_center()
                    .child(edge_label(("ruler-x", i), x, div().rounded_b_sm(), cx))
                    .into_any_element(),
            );
        }
        let vertical = z_positions(height, short, self.bottom_inset());
        for (i, at) in vertical.into_iter().enumerate() {
            let offset = px(at as f32);
            let z = camera.world(camera.bounds.origin + point(px(0.), offset))[1];
            labels.push(
                h_flex()
                    .absolute()
                    .left_0()
                    .top(offset - px(14.))
                    .h(px(28.))
                    .child(edge_label(("ruler-z", i), z, div().rounded_r_sm(), cx))
                    .into_any_element(),
            );
        }
        labels
    }
}

impl SeedMap {
    pub(super) fn cursor_block(&self) -> Option<[i32; 2]> {
        let at = self.pointer.filter(|at| self.camera.bounds.contains(at))?;
        Some(self.camera.world(at).map(|v| v.floor() as i32))
    }

    pub(super) fn cursor_readout(&self, cx: &App) -> Option<AnyElement> {
        let at = self.cursor_block()?;
        let controls = if self.has_visits() { 80. } else { 0. };
        let width = if self.chrome.expanded {
            f32::from(self.camera.bounds.size.width)
        } else {
            self.split.width() - controls
        };
        if self.chrome.layers_open
            || self.chrome.settings_open
            || self.chrome.nearby.open
            || self.underground_mode()
            || width < 560.
        {
            return None;
        }
        let [x, z] = at;
        let mut row = h_flex()
            .id("map-cursor")
            .min_w_0()
            .gap_2()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(Label::new(format!("X {x}  Z {z}")).flex_shrink_0());
        if self.chrome.chunk_grid && width >= 960. {
            let [cx_, cz] = at.map(|v| v.div_euclid(16).to_string());
            let chunk = tr(cx, "seed-map.cursor-chunk")
                .replace("{x}", &cx_)
                .replace("{z}", &cz);
            row = row.child(Label::new(chunk).flex_shrink_0());
        }
        if width >= 740.
            && let Some(id) = self.tiles.sample(at, self.camera.level())
        {
            let (color, key) = biome(id);
            row = row
                .child(
                    div()
                        .size(px(10.))
                        .rounded_full()
                        .bg(axlauncher_ui::rgb(color)),
                )
                .child(Label::new(tr(cx, key)).truncate());
        }
        Some(row.into_any_element())
    }

    pub(super) fn toggle_ruler(&mut self) {
        if self.chrome.measuring {
            self.stop_measuring();
            return;
        }
        self.chrome.measuring = true;
        if self.details.is_none() {
            self.clear_selection();
        }
    }

    pub(super) fn stop_measuring(&mut self) {
        self.chrome.measuring = false;
        self.ruler.clear();
    }

    pub(super) fn measurement(&self) -> Option<[[i32; 2]; 2]> {
        match self.ruler.as_slice() {
            [a, b] => Some([*a, *b]),
            [a] if self.chrome.measuring => self.cursor_block().map(|b| [*a, b]),
            _ => None,
        }
    }

    pub(super) fn measurement_label(&self, cx: &App) -> Option<String> {
        if !self.chrome.measuring {
            return None;
        }
        if self.ruler.is_empty() {
            return Some(tr(cx, "seed-map.ruler-start").to_owned());
        }
        let Some([a, b]) = self.measurement() else {
            return Some(tr(cx, "seed-map.ruler-end").to_owned());
        };
        let dx = b[0] - a[0];
        let dz = b[1] - a[1];
        let distance = f64::from(dx).hypot(f64::from(dz)).round();
        let label = tr(cx, "seed-map.distance").replace("{distance}", &distance.to_string());
        Some(if self.camera.bounds.size.width >= px(530.) {
            format!("{label}  ·  ΔX {dx}  ΔZ {dz}")
        } else {
            label
        })
    }
}

/// Chunk labels need this much room between grid lines to stay legible.
const CHUNK_LABEL_ROOM: f64 = 28.;

impl SeedMap {
    /// Keep chunk numbers on a separate line from the block coordinates.
    pub(super) fn chunk_labels(&self) -> Vec<AnyElement> {
        let camera = self.camera;
        let pitch = CHUNK / camera.scale;
        if !self.chrome.chunk_grid || pitch < CHUNK_LABEL_ROOM {
            return Vec::new();
        }
        let [left, top] = camera
            .world(camera.bounds.origin)
            .map(|v| (v.floor() as i32).div_euclid(16));
        let [right, bottom] = camera
            .world(camera.bounds.bottom_right())
            .map(|v| (v.ceil() as i32).div_euclid(16));
        let label = |id: (&'static str, usize), value: i32| {
            div()
                .id(id)
                .absolute()
                .px_1()
                .rounded_sm()
                .text_size(px(11.))
                .text_color(axlauncher_ui::rgb(0xFFFFFF))
                .bg(axlauncher_ui::rgba(0x000000A4))
                .child(value.to_string())
        };
        let width = f32::from(camera.bounds.size.width);
        let height = f32::from(camera.bounds.size.height);
        let x_inset = if self.short_map() { 144. } else { 64. };
        let z_start = if self.short_map() { 76. } else { 54. };
        let stride = (68. / pitch).ceil() as i32;
        let skip = |c: &i32| c.rem_euclid(stride) == 0;
        let mut labels = Vec::new();
        let x_at = |x| f32::from(camera.screen([x * 16, 0]).x - camera.bounds.origin.x);
        let visible = |x: &i32| (x_inset..=width - x_inset - 66.).contains(&x_at(*x));
        for (i, x) in (left..=right).filter(skip).filter(visible).enumerate() {
            labels.push(
                label(("chunk-x", i), x)
                    .left(px(x_at(x) + 3.))
                    .top(px(30.))
                    .into_any_element(),
            );
        }
        let z_at = |z| f32::from(camera.screen([0, z * 16]).y - camera.bounds.origin.y);
        let end = height - self.bottom_inset();
        let visible = |z: &i32| (z_start..=end).contains(&z_at(*z));
        for (i, z) in (top..=bottom).filter(visible).enumerate() {
            labels.push(
                label(("chunk-z", i), z)
                    .left(px(86.))
                    .top(px(z_at(z) + 3.))
                    .into_any_element(),
            );
        }
        labels
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/lab/src/seed_map/canvas/rulers.rs"]
mod tests;
