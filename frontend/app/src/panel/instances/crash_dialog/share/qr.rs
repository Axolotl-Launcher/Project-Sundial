// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::RenderImage;
use image::{Frame, Rgba, RgbaImage};
use qrcodegen::{QrCode, QrCodeEcc};
use std::sync::Arc;

pub(super) fn render(url: &str) -> Option<Arc<RenderImage>> {
    let code = QrCode::encode_text(url, QrCodeEcc::Medium).ok()?;
    // Four white modules on each edge keep the code scannable in both themes.
    let side = u32::try_from(code.size() + 8).ok()? * 6;
    let image = RgbaImage::from_fn(side, side, |x, y| {
        let dark = code.get_module((x / 6) as i32 - 4, (y / 6) as i32 - 4);
        let shade = if dark { 0 } else { 255 };
        Rgba([shade, shade, shade, 255])
    });
    Some(Arc::new(RenderImage::new(vec![Frame::new(image)])))
}
