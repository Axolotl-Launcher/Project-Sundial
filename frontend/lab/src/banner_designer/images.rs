// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Cached nearest-neighbour banner bitmaps for GPUI's bilinear image sampling.

use axlauncher_core::desktop::banner_designer::{
    BANNER_FACE_HEIGHT, BANNER_FACE_WIDTH, BannerDesign, render_banner_pixels,
};
use axlauncher_ui::{App, RenderImage, defer_drop_image};
use image::{Frame, RgbaImage, imageops::FilterType};
use std::{cell::RefCell, collections::HashMap, sync::Arc};

#[derive(Default)]
pub(super) struct BannerImages {
    cache: RefCell<HashMap<(BannerDesign, u32), Arc<RenderImage>>>,
}

impl BannerImages {
    /// Caches nearest-neighbour upscales so banner previews keep crisp texel edges.
    pub(super) fn image(&self, design: &BannerDesign, scale: u32) -> Arc<RenderImage> {
        let scale = scale.max(1);
        let key = (design.clone(), scale);
        if let Some(image) = self.cache.borrow().get(&key) {
            return image.clone();
        }
        let image = build(design, scale);
        self.cache.borrow_mut().insert(key, image.clone());
        image
    }

    /// Drops every bitmap; call when the design or an open dialog changes.
    pub(super) fn clear(&mut self, cx: &mut App) {
        for (_, image) in self.cache.get_mut().drain() {
            defer_drop_image(image, cx);
        }
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.cache.borrow().len()
    }
}

fn build(design: &BannerDesign, scale: u32) -> Arc<RenderImage> {
    let pixels = render_banner_pixels(design);
    let Some(source) = RgbaImage::from_raw(BANNER_FACE_WIDTH, BANNER_FACE_HEIGHT, pixels) else {
        tracing::warn!("Banner renderer returned an incomplete RGBA face");
        return Arc::new(RenderImage::new(vec![Frame::new(RgbaImage::new(
            BANNER_FACE_WIDTH,
            BANNER_FACE_HEIGHT,
        ))]));
    };
    let mut frame = if scale > 1 {
        image::imageops::resize(
            &source,
            BANNER_FACE_WIDTH * scale,
            BANNER_FACE_HEIGHT * scale,
            FilterType::Nearest,
        )
    } else {
        source
    };
    // GPUI's image renderer reads blue, green, red, alpha byte order.
    for pixel in frame.pixels_mut() {
        let [red, green, blue, alpha] = pixel.0;
        *pixel = image::Rgba([blue, green, red, alpha]);
    }
    Arc::new(RenderImage::new(vec![Frame::new(frame)]))
}

#[cfg(test)]
#[path = "../../../../tests/frontend/lab/src/banner_designer/images.rs"]
mod tests;
