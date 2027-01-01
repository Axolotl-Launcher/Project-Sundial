// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use gpui::WindowBackgroundAppearance::{Blurred, MicaAltBackdrop, Opaque};

#[test]
fn only_macos_uses_blur_and_it_keeps_a_theme_tint() {
    assert_eq!(super::shell_backdrop("macos", None), Blurred);
    assert_eq!(super::shell_backdrop("linux", Some("10.0.26100")), Opaque);
    assert_eq!(super::shell_backdrop("windows", None), Opaque);
    assert_eq!(
        super::shell_backdrop("windows", Some("10.0.22621")),
        MicaAltBackdrop
    );
    for dark in [false, true] {
        for appearance in [gpui::WindowAppearance::Light, gpui::WindowAppearance::Dark] {
            let tint = super::chrome_opacity(Blurred, dark, appearance);
            assert!(tint > 0. && tint < 1.);
        }
    }
}

#[test]
fn mica_alt_requires_the_windows_system_backdrop_api() {
    assert!(super::supports_mica_alt(Some("10.0.22621")));
    assert!(super::supports_mica_alt(Some("10.0.26100")));
    for version in [
        None,
        Some("10.0.22000"),
        Some("10.0.22620"),
        Some("10.0.invalid"),
    ] {
        assert!(!super::supports_mica_alt(version));
    }
}

#[test]
fn native_chrome_preserves_contrast_across_theme_changes() {
    use gpui::WindowAppearance::{Dark, Light};

    for (dark, matching, opposite) in [(true, Dark, Light), (false, Light, Dark)] {
        assert_eq!(super::chrome_opacity(Opaque, dark, matching), 1.);
        assert_eq!(super::chrome_opacity(MicaAltBackdrop, dark, matching), 0.);
        let tint = super::chrome_opacity(MicaAltBackdrop, dark, opposite);
        assert!(tint > 0. && tint < 1.);
    }
}
