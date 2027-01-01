// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn default_is_the_exact_original_in_both_modes() {
    for mode in [Palette::Light, Palette::Dark] {
        let scheme = Accent::default().scheme(mode);
        assert_eq!(&scheme.colors, mode.colors());
        assert_eq!(&scheme.list, mode.list_colors());
    }
}

#[test]
fn atmosphere_only_tints_neutral_surfaces_and_keeps_status_and_download_colors() {
    for mode in [Palette::Light, Palette::Dark] {
        let original = mode.colors();
        for rgb in [[0, 150, 240], Accent::default().rgb] {
            let classic = Accent {
                rgb,
                atmosphere: false,
            }
            .scheme(mode);
            let tinted = Accent {
                rgb,
                atmosphere: true,
            }
            .scheme(mode);
            let colors = tinted.colors;
            assert_eq!(classic.colors.workspace, original.workspace);
            assert_eq!(classic.colors.sidebar, original.sidebar);
            assert_ne!(colors.sidebar, original.sidebar);
            assert_ne!(colors.workspace, original.workspace);
            assert_eq!(colors.primary, classic.colors.primary);
            assert_eq!(colors.download, original.download);
            assert_eq!(colors.amber, original.amber);
            assert_eq!(colors.teal, original.teal);
            assert_eq!(colors.danger_text, original.danger_text);
            assert_eq!(tinted.list.selected, colors.accent_soft);
            assert_eq!(tinted.list.odd, colors.workspace);
            assert_eq!(colors.nav_selected, colors.accent_soft);
        }
    }
}

#[test]
fn custom_extremes_and_presets_keep_contrast_in_both_modes() {
    for value in [
        0, WHITE, 0xFFFF00, 0x00FF00, 0xFF0000, 0x0000FF, 0xCCCCCC, 0x8954D9, 0x5965D8, 0x1674D1,
        0x00877F, 0x288448, 0xC45B18, 0xD13D50,
    ] {
        let [_, r, g, b] = value.to_be_bytes();
        for mode in [Palette::Light, Palette::Dark] {
            for atmosphere in [true, false] {
                let accent = Accent {
                    rgb: [r, g, b],
                    atmosphere,
                };
                assert!(contrast(accent.swatch_ink(), value) >= 4.5);
                let colors = accent.scheme(mode).colors;
                assert_ne!(colors.primary, colors.primary_hover);
                assert_ne!(colors.primary_hover, colors.primary_active);
                for bg in [colors.primary, colors.primary_hover, colors.primary_active] {
                    assert!(contrast(WHITE, bg) >= 4.5, "{value:x} button {bg:x}");
                }
                for bg in [
                    colors.card,
                    colors.sidebar,
                    colors.accent_soft,
                    colors.accent_soft_active,
                    colors.menu_hover >> 8,
                ] {
                    assert!(
                        contrast(colors.accent_text, bg) >= 7.,
                        "{value:x} text on {bg:x}"
                    );
                    assert!(contrast(colors.focus, bg) >= 3., "{value:x} ring on {bg:x}");
                }
            }
        }
    }
}
