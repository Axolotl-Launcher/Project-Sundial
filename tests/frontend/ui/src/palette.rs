// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{Rgba, rgb, rgba};
use gpui_kit::component::try_parse_color;

#[cfg(feature = "test-support")]
#[derive(Default)]
struct FontProbe(Vec<crate::SharedString>);

#[cfg(feature = "test-support")]
impl kit::Render for FontProbe {
    fn render(
        &mut self,
        window: &mut kit::Window,
        _: &mut kit::Context<'_, Self>,
    ) -> impl kit::IntoElement {
        use kit::ParentElement as _;
        self.0.push(window.text_style().font_family);
        kit::div().child("Axolotl 启动器")
    }
}

#[cfg(feature = "test-support")]
#[test]
fn warning_notice_colors_use_palette_roles() {
    let app = kit::TestAppContext::single();
    app.update(|cx| {
        Palette::Dark.install(cx);
        let dark = warning_notice_colors(cx);
        let dark_roles = Palette::Dark.colors();
        assert_eq!(dark.border, rgb(dark_roles.amber).into());
        assert_eq!(dark.fill, rgba(dark_roles.amber_fill).into());
        Palette::Light.install(cx);
        let light = warning_notice_colors(cx);
        let light_roles = Palette::Light.colors();
        assert_eq!(light.border, rgb(light_roles.amber).into());
        assert_eq!(light.fill, rgba(light_roles.amber_fill).into());
        assert_ne!(dark.border, light.border);
        assert_ne!(dark.fill, light.fill);
    });
    app.quit();
}

#[cfg(feature = "test-support")]
#[test]
fn installing_a_palette_without_bundled_faces_keeps_the_platform_font() {
    let app = kit::TestAppContext::single();
    app.update(|cx| {
        Palette::Light.install(cx);
        assert_eq!(cx.theme().font_family, Theme::default().font_family);
    });
    app.quit();
}

#[cfg(feature = "test-support")]
#[test]
fn first_frame_and_theme_switch_use_the_same_ui_family() -> kit::Result<()> {
    use crate::AppContext as _;

    for (initial, next) in [
        (Palette::Dark, Palette::Light),
        (Palette::Light, Palette::Dark),
    ] {
        let app = kit::TestAppContext::single();
        let executor = app.executor();
        let faces = fonts::decode()?.into_iter().map(move |face| {
            assert!(!executor.is_main_thread());
            Ok(face)
        });
        crate::test_window!(&app, |cx| initial.install_with_fonts(cx, Ok(faces)));
        let (_, probe) = crate::test_window!(&app, |cx| {
            let options = crate::WindowOptions::default();
            kit::open_window(options, cx, |_, cx| cx.new(|_| FontProbe::default()))
        })?;
        let first_frames = app.read(|cx| probe.read(cx).0.len());
        assert!(first_frames > 0);
        app.update(|cx| next.apply(cx));
        app.read(|cx| {
            let families = &probe.read(cx).0;
            assert!(families.len() > first_frames);
            assert!(
                families.iter().all(|name| name.as_str() == fonts::FAMILY),
                "{families:?}"
            );
        });
        app.quit();
    }
    Ok(())
}

#[test]
fn config_applies_the_palette_in_both_modes() {
    for (palette, workspace, chrome, primary, secondary) in [
        (Palette::Dark, 0x11101D, 0x3A3550, 0xDA2576, 0x302E41),
        (Palette::Light, 0xFFFFFF, 0xE8EDF2, 0xDA2576, 0xF0F3F6),
    ] {
        let mut base = ThemeConfig::default();
        base.mode = palette.mode();
        let mut theme = Theme::default();
        theme.apply_config(&Rc::new(palette.configure(
            &base,
            palette.colors(),
            palette.list_colors(),
        )));
        assert_eq!(theme.is_dark(), palette == Palette::Dark);
        assert_eq!(theme.tokens.background.color, rgb(workspace).into());
        assert_eq!(theme.overlay.a, 0.);
        assert_eq!(theme.tokens.title_bar.color, rgb(chrome).into());
        assert_eq!(theme.tokens.sidebar.color, theme.tokens.title_bar.color);
        assert_eq!(theme.title_bar_border, theme.sidebar_border);
        assert_ne!(theme.list_hover, theme.group_box);
        assert_ne!(theme.background, theme.secondary);
        assert_eq!(
            theme.tokens.group_box.color,
            rgb(palette.colors().pane).into()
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
fn dark_menus_step_up_from_the_page_and_keep_selection_pink() {
    let colors = Palette::Dark.colors();
    assert_eq!(colors.card, 0x292838);
    assert_eq!(colors.menu_bg, 0x312D4E);
    assert_eq!(colors.menu_hover, 0x3F3B5FFF);
    assert_eq!(colors.menu_selected_bg, 0x4B1F32);
    assert_eq!(colors.accent_text, 0xFFAFCE);
    assert!(luminance(rgb(colors.menu_bg)) > luminance(rgb(colors.card)));
    assert!(luminance(rgba(colors.menu_hover)) > luminance(rgb(colors.menu_bg)));
}

#[test]
fn dark_status_labels_pair_light_ink_with_their_own_tinted_backgrounds() {
    let colors = Palette::Dark.colors();
    for (ink, fill, expected) in [
        (colors.teal, colors.teal_fill >> 8, (0x8EE0AB, 0x173523)),
        (colors.amber, colors.amber_fill >> 8, (0xF8C885, 0x402C12)),
        (colors.danger_text, colors.danger_fill, (0xFDA19A, 0x47211E)),
    ] {
        assert_eq!((ink, fill), expected);
        assert!(contrast(rgb(ink), rgb(fill)) >= 7.);
    }
}

#[test]
fn dark_control_states_keep_the_download_pill_independent() {
    let colors = Palette::Dark.colors();
    assert_eq!(colors.secondary_hover, 0x3A384E);
    assert_eq!(colors.secondary_active, colors.secondary_hover);
    assert_eq!(colors.focus, 0xF06AA6);
    assert_eq!(colors.auxiliary_icon, 0x8F8EA1);
    assert_eq!(colors.disabled, 0x686774);
    assert_eq!(Palette::Dark.supporting_icon(), rgb(0x8F8EA1).into());
    assert_eq!(Palette::Light.supporting_icon(), rgb(0x414C57).into());
    assert_eq!(colors.download.accent, 0xFF76A7);
    assert_eq!(colors.download.fill, 0x3D485F);
    assert_ne!(colors.download.track, colors.progress_track);
}

#[test]
fn light_labels_meet_aaa_on_their_surfaces() {
    let colors = Palette::Light.colors();
    for (ink, fill) in [
        (colors.teal, colors.teal_fill),
        (colors.amber, colors.amber_fill),
        (colors.accent_text, (colors.accent_soft << 8) | 0xff),
    ] {
        assert!(contrast(rgb(ink), rgba(fill)) >= 7.);
    }
    for fill in [
        colors.workspace,
        colors.sidebar,
        colors.tag,
        colors.progress_track,
    ] {
        assert!(
            contrast(
                rgb(fill),
                try_parse_color(colors.muted_text).unwrap().into()
            ) >= 7.
        );
        assert!(contrast(rgb(fill), rgb(colors.focus)) >= 3.);
    }
}

#[test]
fn normal_control_text_has_readable_contrast() {
    for palette in [Palette::Dark, Palette::Light] {
        let colors = palette.colors();
        let color = |value| try_parse_color(value).expect("valid design color");
        for primary in [colors.primary, colors.primary_hover, colors.primary_active] {
            assert!(
                contrast(rgb(primary), color(colors.on_primary).into()) >= 4.5,
                "{} on {primary}",
                colors.on_primary,
            );
        }
        assert!(contrast(colors.recessed().into(), color(colors.muted_text).into()) >= 4.5);
        assert!(contrast(rgb(colors.secondary), color(colors.foreground).into()) >= 4.5);
        assert!(
            contrast(
                color(colors.switch_track).into(),
                rgb(colors.switch_off_thumb)
            ) >= 3.
        );
        assert!(contrast(rgb(colors.accent_soft), rgb(colors.accent_text)) >= 4.5);
        for fill in [
            colors.accent_soft_hover,
            colors.accent_soft_active,
            colors.menu_selected_hover,
        ] {
            assert!(contrast(rgb(fill), rgb(colors.accent_text)) >= 4.5);
        }
        assert!(contrast(rgb(colors.nav_selected), rgb(colors.accent_text)) >= 4.5);
        assert!(contrast(rgb(colors.menu_selected_bg), rgb(colors.accent_text)) >= 4.5);
        assert!(contrast(rgb(colors.preview_surface), rgb(colors.teal)) >= 4.5);
        for surface in [
            colors.card,
            colors.pane,
            colors.plate,
            colors.menu_bg,
            colors.preview_surface,
            colors.project_selected,
        ] {
            assert!(contrast(rgb(surface), color(colors.muted_text).into()) >= 4.5);
        }
    }
}

#[test]
fn selected_controls_keep_distinct_states_while_plain_icons_share_a_highlight() {
    for palette in [Palette::Dark, Palette::Light] {
        let colors = palette.colors();
        assert_ne!(colors.accent_soft_hover, colors.accent_soft);
        assert_ne!(colors.accent_soft_active, colors.accent_soft);
        assert_ne!(colors.accent_soft_active, colors.accent_soft_hover);
        assert_ne!(colors.accent_soft_hover, colors.icon_button_hover);
        assert_eq!(colors.icon_button_active, colors.icon_button_hover);
        assert_ne!(colors.menu_selected_hover, colors.menu_selected_bg);
        assert_eq!(
            colors.menu_selected_hover == colors.menu_hover >> 8,
            palette == Palette::Dark
        );
    }
}

#[cfg(feature = "test-support")]
#[test]
fn only_dark_cards_and_controls_replace_drop_shadows_with_highlights() {
    let app = kit::TestAppContext::single();
    app.update(|cx| {
        Palette::Dark.install(cx);
        for (shadows, edge) in [
            (crate::panel_shadow(cx), 0xFFFFFF12),
            (crate::control_shadow(cx), 0xFFFFFF0A),
        ] {
            assert!(shadows.iter().all(|shadow| shadow.inset));
            assert_eq!(shadows[0].color, rgba(edge).into());
            assert_eq!(shadows[0].spread_radius, crate::px(1.));
            assert_eq!(shadows[1].offset.y, crate::px(1.));
        }
        Palette::Light.apply(cx);
        assert!(crate::panel_shadow(cx).iter().all(|shadow| !shadow.inset));
        assert!(crate::control_shadow(cx).iter().all(|shadow| !shadow.inset));
    });
    app.quit();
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
        let config = palette.configure(
            &ThemeConfig::default(),
            palette.colors(),
            palette.list_colors(),
        );
        let colors = palette.colors();
        assert_eq!(config.colors.input.as_deref(), Some(colors.control_border));
        assert_ne!(config.colors.input, config.colors.border);
    }
}

#[cfg(feature = "test-support")]
struct DialogHost;

#[cfg(feature = "test-support")]
impl kit::Render for DialogHost {
    fn render(
        &mut self,
        window: &mut kit::Window,
        cx: &mut kit::Context<'_, Self>,
    ) -> impl kit::IntoElement {
        use kit::{ParentElement, Styled};
        kit::div()
            .size_full()
            .children(crate::dialog_smoke(window, cx))
    }
}

#[cfg(feature = "test-support")]
#[test]
fn dialog_smoke_fades_in_and_reverses_on_dismissal() -> kit::Result<()> {
    use crate::{AppContext, WindowExt};
    use std::time::Duration;
    let app = kit::TestAppContext::single();
    let (handle, _) = crate::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(false);
        kit::open_window(crate::WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| DialogHost)
        })
    })?;
    let mut window = kit::VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| window.draw(cx).clear(cx));
    window.update(|window, cx| {
        crate::open_quiet_dialog(window, cx, |dialog, _, _| dialog.title("Smoke"));
    });
    window.run_until_parked();
    smoke_alpha(&mut window);
    let clock = app.executor();
    clock.advance_clock(Duration::from_millis(60));
    let entering = smoke_alpha(&mut window);
    assert!(
        entering > 0. && entering < 0.55,
        "Smoke alpha at 60ms: {entering}"
    );
    clock.advance_clock(Duration::from_millis(180));
    let rest = smoke_alpha(&mut window);
    assert!((rest - 140. / 255.).abs() < 0.01);
    window.update(|window, cx| window.close_dialog(cx));
    smoke_alpha(&mut window);
    clock.advance_clock(Duration::from_millis(60));
    let leaving = smoke_alpha(&mut window);
    assert!(leaving > 0. && leaving < rest);
    window.update(|window, cx| {
        crate::open_quiet_dialog(window, cx, |dialog, _, _| dialog.title("Reopen"));
    });
    assert!((smoke_alpha(&mut window) - leaving).abs() < 0.01);
    clock.advance_clock(Duration::from_millis(60));
    assert!(smoke_alpha(&mut window) > leaving);
    window.update(|window, cx| window.close_dialog(cx));
    smoke_alpha(&mut window);
    clock.advance_clock(Duration::from_millis(220));
    assert_eq!(smoke_alpha(&mut window), 0.);
    app.quit();
    Ok(())
}

#[cfg(feature = "test-support")]
fn smoke_alpha(window: &mut kit::VisualTestContext) -> f32 {
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let size = window.viewport_size().scale(window.scale_factor());
        window
            .painted_quads()
            .into_iter()
            .filter(|quad| quad.bounds.size == size)
            .filter_map(|quad| quad.background.as_solid())
            .filter(|fill| fill.l == 0. && fill.a < 1.)
            .map(|fill| fill.a)
            .fold(0., f32::max)
    })
}
