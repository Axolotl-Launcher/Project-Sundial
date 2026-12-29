// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Prefer a free side of the pin. On narrow maps use the larger vertical space instead.

use axlauncher_ui::{ElementId, Pixels, Point, kit::Size};

/// Inset in logical pixels between the map popup and the viewport edge.
const MARGIN: f32 = 10.;
const GAP: f32 = 18.;
const CARD_WIDTH: f32 = 272.;
/// The bottom toolbar is 58 px high, with an inset and a gap above it.
const TOOLBAR: f32 = 80.;

pub(super) struct Placement {
    pub left: f32,
    pub width: f32,
    pub offset: f32,
    pub above: bool,
    pub max_height: f32,
}

pub(super) fn pin_id(name: &'static str, [x, z]: [i32; 2]) -> ElementId {
    (name, (u64::from(x as u32) << 32) | u64::from(z as u32)).into()
}

pub(super) fn place(at: Point<Pixels>, size: Size<Pixels>, toolbar: bool) -> Placement {
    let (x, y) = (f32::from(at.x), f32::from(at.y));
    let (w, h) = (f32::from(size.width), f32::from(size.height));
    let side_space = x.max(w - x) - MARGIN - GAP;
    let width = if side_space >= 182. {
        CARD_WIDTH.min(side_space)
    } else {
        CARD_WIDTH.min((w - 2. * MARGIN).max(0.))
    };
    let right = (w - MARGIN - width).max(MARGIN);
    let bottom = (h - if toolbar { TOOLBAR } else { MARGIN }).max(MARGIN);
    let (left, beside) = if x + GAP <= right {
        (x + GAP, true)
    } else if x - GAP - width >= MARGIN {
        (x - GAP - width, true)
    } else {
        ((x - width / 2.).clamp(MARGIN, right), false)
    };
    let top = if beside {
        (y - 32.).min(bottom - 190.)
    } else {
        y + GAP
    };
    let base = if beside {
        (y + 32.).max(MARGIN + 190.)
    } else {
        y - GAP
    };
    let above = base - MARGIN > bottom - top;
    let (offset, max_height) = if above {
        let edge = base.clamp(MARGIN, bottom);
        (h - edge, edge - MARGIN)
    } else {
        let edge = top.clamp(MARGIN, bottom);
        (edge, bottom - edge)
    };
    Placement {
        left: left.clamp(MARGIN, right),
        width,
        offset,
        above,
        max_height,
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/lab/src/seed_map/controls/popup/placement.rs"]
mod tests;
