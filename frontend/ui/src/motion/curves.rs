// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Shared durations and easing curves for theme and content transitions.

use std::time::Duration;

use gpui_kit::base::Easing;

/// How long hover, row and list-item state changes take.
pub const HOVER_DURATION: Duration = Duration::from_millis(160);
pub const PAGE_SLIDE: Duration = Duration::from_millis(200);
pub const HORIZONTAL_SLIDE: Duration = Duration::from_millis(280);

/// Fluent's gentle deceleration for shared dialog, page and selection transitions.
pub const DECELERATE_MIN: Easing = Easing::CubicBezier {
    x1: 0.33,
    y1: 0.,
    x2: 0.1,
    y2: 1.,
};

// Fluent UI curveEasyEase, curveDecelerateMid and curveDecelerateMin.
// Reveal the incoming content early so its travel is visible.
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
// WinUI SlideNavigationTransitionInfo uses different splines on either
// side of the swap. The incoming page covers most of its travel early.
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
/// Curve shared by controls and content that move between positions.
pub const EASE_MOVE: Easing = Easing::CubicBezier {
    x1: 0.2,
    y1: 0.,
    x2: 0.,
    y2: 1.,
};
