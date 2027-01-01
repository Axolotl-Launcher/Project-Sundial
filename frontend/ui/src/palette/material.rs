// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::{Arc, LazyLock};

use image::{Frame, Rgba, RgbaImage};

use crate::{
    ActiveTheme, App, Bounds, Corners, IntoElement, Pixels, RenderImage, Styled, Window, canvas,
    gpui::fill, linear_color_stop, linear_gradient, point, px, rgb, size,
};

const PAGE_LIGHT: u32 = 0x1D1B2D;
const LIGHT_DEPTH: Pixels = px(360.);
const GRAIN_SIDE: u32 = 256;
const GRAIN_ALPHA: u8 = 20;

static GRAIN: LazyLock<Arc<RenderImage>> = LazyLock::new(|| {
    let mut state = 0x3A35_5021_u32;
    let pixels = RgbaImage::from_fn(GRAIN_SIDE, GRAIN_SIDE, |_, _| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let sample = state.to_le_bytes();
        let alpha = if sample[0] < 32 {
            sample[1] % (GRAIN_ALPHA + 1)
        } else {
            0
        };
        Rgba([255, 255, 255, alpha])
    });
    Arc::new(RenderImage::new(vec![Frame::new(pixels)]))
});

pub(crate) fn page_light() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |bounds, (), window, cx| {
            let height = bounds.size.height;
            if height <= Pixels::ZERO {
                return;
            }
            let background = linear_gradient(
                180.,
                linear_color_stop(rgb(PAGE_LIGHT), 0.),
                linear_color_stop(cx.theme().background, (LIGHT_DEPTH / height).min(1.)),
            );
            window.paint_quad(fill(bounds, background).corner_radii(crate::PAGE_RADIUS));
        },
    )
    .absolute()
    .inset_0()
}

pub(crate) fn grain(radius: Pixels, cx: &App) -> Option<impl IntoElement> {
    let enabled = cx.theme().is_dark()
        && crate::mode::mode_capabilities(cx).is_none_or(|mode| mode.allows_expensive_effects());
    enabled.then(|| {
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| paint_grain(bounds, radius, window),
        )
        .absolute()
        .inset_0()
    })
}

fn paint_grain(bounds: Bounds<Pixels>, radius: Pixels, window: &mut Window) {
    if bounds.size.width <= Pixels::ZERO || bounds.size.height <= Pixels::ZERO {
        return;
    }
    let side = px(GRAIN_SIDE as f32);
    let columns = (bounds.size.width / side).ceil() as usize;
    let rows = (bounds.size.height / side).ceil() as usize;
    let width = bounds.size.width / columns as f32;
    let height = bounds.size.height / rows as f32;
    for row in 0..rows {
        for column in 0..columns {
            let origin = bounds.origin + point(width * column as f32, height * row as f32);
            let corner = |outer| if outer { radius } else { Pixels::ZERO };
            let corners = Corners {
                top_left: corner(column == 0 && row == 0),
                top_right: corner(column + 1 == columns && row == 0),
                bottom_left: corner(column == 0 && row + 1 == rows),
                bottom_right: corner(column + 1 == columns && row + 1 == rows),
            };
            let tile = Bounds::new(origin, size(width, height));
            let image = Bounds::new(origin, size(side, side));
            if let Err(error) = window.paint_image(tile, image, corners, GRAIN.clone(), 0, false) {
                tracing::warn!(%error, "Could not paint surface grain");
                return;
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/frontend/ui/src/palette/material.rs"]
mod tests;
