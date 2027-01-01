// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{MAX_BELOW, Pixels};

pub(super) struct TitleViewport {
    bottom: f32,
}

impl TitleViewport {
    pub(super) fn layout(
        available: Pixels,
        height: Pixels,
        pitch: Pixels,
        above: Pixels,
        position: f32,
        count: usize,
    ) -> (Self, usize, Pixels) {
        let viewport = Self::new(available, height, pitch);
        let visible = viewport.visible_end(position, count);
        let approach = above + (pitch * viewport.clear_until()).max(height);
        (viewport, visible, approach)
    }

    pub(super) fn new(available: Pixels, height: Pixels, pitch: Pixels) -> Self {
        Self {
            bottom: ((available - height * 0.5) / pitch).clamp(0., MAX_BELOW + 0.5),
        }
    }

    pub(super) fn visible_end(&self, position: f32, count: usize) -> usize {
        let last = (position + self.bottom).floor() as usize;
        (last + 1).min(count)
    }

    pub(super) fn clear_until(&self) -> f32 {
        (self.bottom.floor() - 2.).max(0.)
    }

    pub(super) fn fade_at(&self, row: f32) -> f32 {
        ((row - self.clear_until()) / 2.5).clamp(0., 1.)
    }

    pub(super) fn row(
        &self,
        distance: f32,
        above: Pixels,
        pitch: Pixels,
        approach: Pixels,
    ) -> (Pixels, f32) {
        let y = above + above * distance.min(0.) + pitch * distance.max(0.);
        let depth = self.fade_at(distance);
        let top = if depth > 0. { y - approach } else { y };
        (top, depth)
    }
}
