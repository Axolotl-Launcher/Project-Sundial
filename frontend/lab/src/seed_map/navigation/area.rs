// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::SeedMap;
use axlauncher_ui::{Context, Pixels, Point, Window};

const AREA_THRESHOLD: f32 = 4.;

pub(super) fn normalized([a, b]: [[i32; 2]; 2]) -> [[i32; 2]; 2] {
    [
        [a[0].min(b[0]), a[1].min(b[1])],
        [a[0].max(b[0]), a[1].max(b[1])],
    ]
}

impl SeedMap {
    pub(super) fn drag_area(
        &mut self,
        start: Point<Pixels>,
        at: Point<Pixels>,
        cx: &mut Context<'_, Self>,
    ) {
        self.stop_measuring();
        let delta = at - start;
        if f32::from(delta.x).hypot(f32::from(delta.y)) <= AREA_THRESHOLD {
            return;
        }
        let corner = |p| self.camera.world(p).map(|v: f64| v.floor() as i32);
        self.area.drag = Some([corner(start), corner(at)]);
        cx.notify();
    }

    pub(super) fn finish_area(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(corners) = self.area.drag.take() else {
            return;
        };
        let rect = normalized(corners);
        self.area.selected = Some(rect);
        self.clear_selection();
        if self.analysis_allowed() {
            self.open_analysis(rect, window, cx);
        }
        cx.notify();
    }

    pub(super) fn area_corners(&self) -> Option<[[i32; 2]; 2]> {
        let [min, max] = normalized(self.area.drag.or(self.area.selected)?);
        Some([min, [max[0] + 1, max[1] + 1]])
    }
}
