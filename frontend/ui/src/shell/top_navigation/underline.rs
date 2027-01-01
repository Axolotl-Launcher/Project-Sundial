// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::motion_tokens::{SLIDE_IN, UNDERLINE_DURATION, UNDERLINE_STRETCH};
use crate::{App, Window};
use gpui_kit::base::{Easing, Interpolate, Transition, transition};

const STRETCH_END: f32 = 1. / 3.;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Underline {
    left_tab: f32,
    right_tab: f32,
}

impl Underline {
    pub(super) fn follow(index: usize, window: &mut Window, cx: &mut App) -> Self {
        let target = Self {
            left_tab: index as f32,
            right_tab: index as f32,
        };
        transition(
            "top-navigation-span",
            target,
            Transition::new(UNDERLINE_DURATION).easing(Easing::Linear),
            window,
            cx,
        )
    }

    pub(super) fn weights(self, index: usize) -> (f32, f32) {
        let weight = |tab: f32| (1. - (tab - index as f32).abs()).max(0.);
        (weight(self.left_tab), weight(self.right_tab))
    }
}

impl Interpolate for Underline {
    fn interpolate(&self, target: &Self, progress: f32) -> Self {
        let left = self.left_tab.min(target.left_tab);
        let right = self.right_tab.max(target.right_tab);
        let start = if left < self.left_tab || right > self.right_tab {
            STRETCH_END
        } else {
            0.
        };
        if progress < start {
            let t = UNDERLINE_STRETCH.sample(progress / STRETCH_END);
            return Self {
                left_tab: self.left_tab.interpolate(&left, t),
                right_tab: self.right_tab.interpolate(&right, t),
            };
        }
        let t = SLIDE_IN.sample((progress - start) / (1. - start));
        Self {
            left_tab: left.interpolate(&target.left_tab, t),
            right_tab: right.interpolate(&target.right_tab, t),
        }
    }
}
