// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{Rgba, rgb};
use gpui_kit::component::try_parse_color;

#[test]
fn config_applies_the_platform_font_and_palette_in_both_modes() {
    for (palette, workspace, chrome, primary, secondary) in [
        (Palette::Dark, 0x1F2231, 0x191A24, 0xF56DA6, 0x3B4159),
        (Palette::Light, 0xEDF1F7, 0xDEE5F0, 0xD6538C, 0xE1E7F0),
    ] {
        let mut base = ThemeConfig::default();
        base.mode = palette.mode();
        let mut theme = Theme::default();
        theme.apply_config(&Rc::new(palette.configure(&base)));
        assert_eq!(theme.is_dark(), palette == Palette::Dark);
        let expected_font = if cfg!(target_os = "linux") {
            "Noto Sans SC"
        } else {
            ".SystemUIFont"
        };
        assert_eq!(theme.font_family.as_str(), expected_font);
        assert_eq!(theme.tokens.background.color, rgb(workspace).into());
        assert_eq!(theme.tokens.title_bar.color, rgb(chrome).into());
        assert_eq!(theme.tokens.sidebar.color, theme.tokens.title_bar.color);
        assert_eq!(
            theme.tokens.group_box.color,
            rgb(palette.colors().card).into()
        );
        assert_eq!(
            theme.tokens.popover.color,
            rgb(palette.colors().menu_bg).into()
        );
        assert_eq!(theme.tokens.primary.color, rgb(primary).into());
        assert_eq!(
            theme.tokens.button_primary.color,
            theme.tokens.primary.color
        );
        assert_eq!(theme.tokens.button_secondary.color, rgb(secondary).into());
        assert_eq!(theme.tokens.button.color, rgb(secondary).into());
        assert_eq!(theme.tokens.tab_active.color, theme.tokens.background.color);
        assert_eq!(
            theme.tokens.success.color,
            rgb(palette.colors().teal).into()
        );
        assert_ne!(theme.tokens.switch.color, theme.tokens.primary.color);
        assert_eq!(theme.tokens.switch_thumb.color, rgb(0xFFFFFF).into());
    }
}

#[test]
fn normal_control_text_has_readable_contrast() {
    for palette in [Palette::Dark, Palette::Light] {
        let colors = palette.colors();
        let color = |value| try_parse_color(value).expect("valid design color");
        for primary in [colors.primary, colors.primary_hover, colors.primary_active] {
            assert!(
                contrast(color(primary).into(), color(colors.on_primary).into()) >= 4.5,
                "{} on {primary}",
                colors.on_primary,
            );
        }
        assert!(contrast(colors.recessed().into(), color(colors.muted_text).into()) >= 4.5);
        assert!(
            contrast(
                color(colors.secondary).into(),
                color(colors.foreground).into()
            ) >= 4.5
        );
        assert!(
            contrast(
                color(colors.switch_track).into(),
                rgb(colors.switch_off_thumb)
            ) >= 3.
        );
        assert!(contrast(rgb(colors.accent_soft), rgb(colors.accent_text)) >= 4.5);
        assert!(contrast(rgb(colors.menu_selected_bg), rgb(colors.accent_text)) >= 4.5);
        assert!(contrast(rgb(colors.preview_surface), rgb(colors.teal)) >= 4.5);
        for surface in [
            colors.card,
            colors.menu_bg,
            colors.preview_surface,
            colors.project_selected,
        ] {
            assert!(contrast(rgb(surface), color(colors.muted_text).into()) >= 4.5);
        }
    }
}

#[cfg(feature = "test-support")]
#[test]
fn highlighted_checked_menu_text_has_readable_contrast() {
    use crate::kit::TestAppContext;
    use crate::surfaces::choice_background;

    let app = TestAppContext::single();
    app.update(|cx| {
        Palette::Dark.install(cx);
        for palette in [Palette::Dark, Palette::Light] {
            palette.apply(cx);
            let fill = choice_background(true, true, cx).expect("highlighted checked fill");
            let colors = palette.colors();
            assert_ne!(fill, Hsla::from(rgb(colors.menu_selected_bg)));
            assert!(
                contrast(fill.into(), rgb(colors.accent_text)) >= 4.5,
                "{palette:?}"
            );
        }
    });
    app.quit();
}

fn contrast(a: Rgba, b: Rgba) -> f32 {
    let a = luminance(a);
    let b = luminance(b);
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn luminance(color: Rgba) -> f32 {
    fn linear(channel: f32) -> f32 {
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

#[test]
fn secondary_controls_use_a_separate_hairline_in_both_palettes() {
    for palette in [Palette::Dark, Palette::Light] {
        let config = palette.configure(&ThemeConfig::default());
        let colors = palette.colors();
        assert_eq!(config.colors.input.as_deref(), Some(colors.control_border));
        assert_ne!(config.colors.input, config.colors.border);
    }
}
