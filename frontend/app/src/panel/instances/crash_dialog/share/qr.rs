// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::RenderImage;
use image::{Frame, Rgba, RgbaImage};
use qrcodegen::{QrCode, QrCodeEcc};
use std::sync::Arc;

pub(super) fn render(url: &str) -> Option<Arc<RenderImage>> {
    let code = QrCode::encode_text(url, QrCodeEcc::Medium).ok()?;
    let side = u32::try_from(code.size().checked_add(8)?)
        .ok()?
        .checked_mul(6)?;
    let mut image = RgbaImage::new(side, side);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let column = i32::try_from(x / 6).ok()? - 4;
        let row = i32::try_from(y / 6).ok()? - 4;
        let shade = if code.get_module(column, row) { 0 } else { 255 };
        *pixel = Rgba([shade, shade, shade, 255]);
    }
    Some(Arc::new(RenderImage::new(vec![Frame::new(image)])))
}
