// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn accent_picker_preserves_rgb_and_the_last_hue_on_gray() {
    for rgb in [
        [0; 3],
        [255; 3],
        [0, 255, 0],
        [255, 0, 0],
        [0, 0, 255],
        [218, 37, 118],
        [7, 81, 234],
    ] {
        assert_eq!(Hsv::from_rgb(rgb, 0.).rgb(), rgb);
    }
    let mut gray = Hsv::from_rgb([128; 3], 0.5);
    assert_eq!(gray.hue, 0.5);
    gray.saturation = 1.;
    assert_eq!(gray.rgb(), [0, 128, 128]);
    gray.hue = 1.;
    assert_eq!(gray.rgb(), [128, 0, 0]);
}
