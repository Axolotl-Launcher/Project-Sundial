// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn transcoded_preview_limits_output_while_the_frame_is_live() {
    let frame = image::RgbaImage::from_fn(32, 24, |x, y| image::Rgba([x as u8, y as u8, 42, 255]));
    let bytes = frame.as_raw().len() as u64;
    let png = encode_preview(frame.clone(), bytes + 4096).unwrap();
    assert_eq!(image::load_from_memory(&png).unwrap().into_rgba8(), frame);
    let limit = bytes + png.len() as u64;
    assert_eq!(encode_preview(frame.clone(), limit).unwrap(), png);
    assert_eq!(
        encode_preview(frame, limit - 1).unwrap_err().kind(),
        io::ErrorKind::FileTooLarge
    );
}
