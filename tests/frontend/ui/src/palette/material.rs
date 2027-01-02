// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn grain_is_sparse_white_and_never_exceeds_eight_percent() {
    let pixels = GRAIN.as_bytes(0).expect("grain frame");
    let mut transparent = 0;
    let mut peak = 0;
    for pixel in pixels.as_chunks::<4>().0 {
        assert_eq!(&pixel[..3], &[255, 255, 255]);
        transparent += usize::from(pixel[3] == 0);
        peak = peak.max(pixel[3]);
    }
    assert_eq!(peak, 20);
    assert!(transparent > pixels.len() / 8);
}

#[cfg(feature = "test-support")]
#[test]
fn a_theme_switch_removes_the_dark_texture() {
    let app = crate::kit::TestAppContext::single();
    app.update(|cx| {
        crate::Palette::Dark.install(cx);
        assert!(grain(crate::PAGE_RADIUS, cx).is_some());
        crate::Palette::Light.apply(cx);
        assert!(grain(crate::PAGE_RADIUS, cx).is_none());
    });
    app.quit();
}
