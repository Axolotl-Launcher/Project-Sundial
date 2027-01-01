// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::time::Duration;

use gpui_kit::base::Easing;

pub const HOVER_DURATION: Duration = Duration::from_millis(160);
pub const PAGE_SLIDE: Duration = Duration::from_millis(200);
pub const HORIZONTAL_SLIDE: Duration = Duration::from_millis(280);
pub(crate) const UNDERLINE_DURATION: Duration = Duration::from_millis(600);
pub(crate) const UNDERLINE_STRETCH: Easing = Easing::CubicBezier {
    x1: 0.9,
    y1: 0.1,
    x2: 1.,
    y2: 0.2,
};

pub const DECELERATE_MIN: Easing = Easing::CubicBezier {
    x1: 0.33,
    y1: 0.,
    x2: 0.1,
    y2: 1.,
};

pub const EASY_EASE: Easing = Easing::CubicBezier {
    x1: 0.33,
    y1: 0.,
    x2: 0.67,
    y2: 1.,
};
pub const DECELERATE_MID: Easing = Easing::CubicBezier {
    x1: 0.,
    y1: 0.,
    x2: 0.,
    y2: 1.,
};
pub const SLIDE_IN: Easing = Easing::CubicBezier {
    x1: 0.1,
    y1: 0.9,
    x2: 0.2,
    y2: 1.,
};
pub const SLIDE_OUT: Easing = Easing::CubicBezier {
    x1: 0.7,
    y1: 0.,
    x2: 1.,
    y2: 0.5,
};
pub const EASE_MOVE: Easing = Easing::CubicBezier {
    x1: 0.2,
    y1: 0.,
    x2: 0.,
    y2: 1.,
};
