// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[cfg(feature = "test-support")]
use crate::instance_cover;
#[cfg(feature = "test-support")]
use crate::{
    Context, Hsla, Modifiers, Render,
    kit::{TestAppContext, VisualTestContext},
    point,
};

#[test]
fn grid_cards_follow_the_reference_metrics() {
    assert_eq!((CARD_RADIUS, CARD_INSET), (px(20.), px(6.)));
    assert_eq!((COVER_HEIGHT, COVER_RADIUS), (px(160.), px(14.)));
    assert_eq!(COVER_BOTTOM_RADIUS, px(4.));
    assert_eq!(
        (BADGE_SIZE, BADGE_RADIUS, BADGE_RING),
        (px(50.), px(14.), px(4.))
    );
    assert_eq!((PILL_HEIGHT, PILL_RADIUS), (px(36.), px(18.)));
    assert_eq!(MARKER_HEIGHT, px(28.));
    assert_eq!(FALLBACK_ICON, px(72.));
}

#[test]
fn the_title_sits_next_to_the_overlapping_icon_in_both_densities() {
    assert_eq!(BADGE_OVERLAP, px(26.));
    assert!(project_card_height(true) < project_card_height(false));
    for compact in [false, true] {
        let cover_bottom = CARD_INSET + project_cover_height(compact);
        let badge_bottom = cover_bottom - BADGE_OVERLAP + BADGE_SIZE + BADGE_RING;
        let title_top = cover_bottom + CARD_BODY_TOP;
        assert!(badge_bottom > title_top && badge_bottom <= title_top + CARD_TITLE_LINE);
        let facts_bottom =
            title_top + CARD_TITLE_LINE + CARD_SUMMARY_LINE + CARD_META_LINE + px(8.);
        assert!(facts_bottom < project_card_height(compact));
    }
}

#[test]
fn fallback_tint_depends_on_the_entire_name() {
    let original = name_color("Axolotl");
    assert_eq!(original, name_color("Axolotl"));
    assert_ne!(original, name_color("Axolotl Plus"));
}

#[cfg(feature = "test-support")]
#[derive(Default)]
struct ResultCard {
    selected: bool,
    opens: usize,
    installs: usize,
}

#[cfg(feature = "test-support")]
impl Render for ResultCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let card = project_card("result", self.selected, false, window, cx);
        let install = div()
            .id("install")
            .size(px(20.))
            .bg(cx.theme().primary)
            .on_click(cx.listener(|view, _, _, cx| {
                cx.stop_propagation();
                view.installs += 1;
            }));
        let cover = project_cover(None, cx).children(card.action.map(|slot| slot.child(install)));
        div().pt(px(8.)).child(
            card.frame
                .w(px(280.))
                .h(project_card_height(false))
                .on_click(cx.listener(|view, _, _, _| view.opens += 1))
                .child(card.surface.child(cover)),
        )
    }
}

#[cfg(feature = "test-support")]
#[test]
fn hovering_keeps_the_result_close_to_its_normal_or_selected_fill() {
    let mut app = TestAppContext::single();
    app.update(|cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
    });
    let dark = Palette::Dark;
    let light = Palette::Light;
    for (palette, selected, expected) in [
        (dark, false, dark.colors().card),
        (dark, true, dark.colors().project_selected),
        (light, false, light.colors().card),
        (light, true, light.colors().project_selected),
    ] {
        let (_, test_window) = app.add_window_view(|_, _| ResultCard {
            selected,
            ..ResultCard::default()
        });
        test_window.update(|window, cx| {
            palette.apply(cx);
            window.simulate_mouse_move(point(px(320.), px(40.)), cx);
            let rest = painted_card_fill(window, cx);
            let expected_fill = |hover| expected_card_fill(palette, selected, expected, hover, cx);
            let highlight = expected_fill(true);
            assert!(rest == expected_fill(false));
            assert_eq!(action_opacity(window), 0.);

            window.simulate_mouse_move(point(px(40.), px(40.)), cx);
            let hovered = painted_card_fill(window, cx);
            assert_eq!(action_opacity(window), 1.);
            assert!(hovered != rest);
            assert!(hovered == highlight, "{palette:?}, selected={selected}");
        });
    }
    app.quit();
}

#[cfg(feature = "test-support")]
fn expected_card_fill(
    palette: Palette,
    selected: bool,
    expected: u32,
    hover: bool,
    cx: &App,
) -> crate::Background {
    use gpui_kit::component::Colorize as _;
    let tint = |color| {
        let base = Hsla::from(rgb(color));
        if hover {
            cx.theme().foreground.mix_oklab(base, 0.045)
        } else {
            base
        }
    };
    if palette == Palette::Dark && !selected {
        crate::linear_gradient(
            180.,
            crate::linear_color_stop(tint(0x292838), 0.),
            crate::linear_color_stop(tint(0x21202F), 1.),
        )
    } else {
        tint(expected).into()
    }
}

#[cfg(feature = "test-support")]
fn action_opacity(window: &Window) -> f32 {
    window
        .painted_quads()
        .into_iter()
        .find(|quad| quad.bounds.size.width.as_f32() == 20. * window.scale_factor())
        .and_then(|quad| quad.background.as_solid())
        .map_or(0., |color| color.a)
}

#[cfg(feature = "test-support")]
fn painted_card_fill(window: &mut Window, cx: &mut App) -> crate::Background {
    window.draw(cx).clear(cx);
    window
        .painted_quads()
        .into_iter()
        .find(|quad| quad.bounds.size.width.as_f32() == 280. * window.scale_factor())
        .expect("the result card paints its surface")
        .background
}

#[cfg(feature = "test-support")]
fn hover_frame(window: &mut VisualTestContext) -> (Pixels, f32) {
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let scale = window.scale_factor();
        let card = window
            .painted_quads()
            .into_iter()
            .find(|quad| quad.bounds.size.width.as_f32() == 280. * scale)
            .expect("card surface");
        (
            px(card.bounds.top().as_f32() / scale),
            action_opacity(window),
        )
    })
}

#[cfg(feature = "test-support")]
#[test]
fn hover_reverses_from_the_current_frame_and_keeps_a_stationary_hit_target() {
    let mut app = TestAppContext::single();
    let duration = app.update(|cx| {
        Palette::Light.install(cx);
        cx.set_reduce_motion(false);
        cx.theme().motion_tokens().duration_fast
    });
    let clock = app.executor();
    let (_, window) = app.add_window_view(|_, _| ResultCard::default());
    let outside = point(px(320.), px(40.));
    let bottom = point(px(40.), px(8.) + project_card_height(false) - px(1.));
    window.simulate_mouse_move(outside, None, Modifiers::default());
    let rest = hover_frame(window);
    assert_eq!(rest, (px(8.), 0.));
    window.simulate_mouse_move(bottom, None, Modifiers::default());
    assert_eq!(hover_frame(window), rest);
    clock.advance_clock(duration / 4);
    let entering = hover_frame(window);
    assert!(entering.1 > 0. && entering.1 < 1.);
    window.simulate_mouse_move(outside, None, Modifiers::default());
    assert_eq!(hover_frame(window), entering);
    clock.advance_clock(duration / 8);
    let leaving = hover_frame(window);
    assert!(leaving.1 > 0. && leaving.1 < entering.1);
    window.simulate_mouse_move(bottom, None, Modifiers::default());
    assert_eq!(hover_frame(window), leaving);
    clock.advance_clock(duration);
    let raised = (rest.0 - px(2.), 1.);
    assert_eq!(hover_frame(window), raised);
    window.simulate_mouse_move(bottom, None, Modifiers::default());
    clock.advance_clock(duration);
    assert_eq!(hover_frame(window), raised);
    window.simulate_mouse_move(outside, None, Modifiers::default());
    assert_eq!(hover_frame(window), raised);
    clock.advance_clock(duration / 2);
    let fading = hover_frame(window);
    assert!(fading.1 > 0. && fading.1 < 0.5);
    clock.advance_clock(duration / 2);
    assert_eq!(hover_frame(window), rest);
    app.quit();
}

#[cfg(feature = "test-support")]
#[test]
fn keyboard_focus_reveals_the_install_action_without_hover() {
    let mut app = TestAppContext::single();
    app.update(|cx| Palette::Light.install(cx));
    let (_, window) = app.add_window_view(|_, _| ResultCard::default());
    assert_eq!(hover_frame(window).1, 0.);
    window.update(|window, cx| window.focus_next(cx));
    assert_eq!(hover_frame(window).1, 1.);
    app.quit();
}

#[cfg(feature = "test-support")]
#[test]
fn a_hidden_install_action_does_not_intercept_the_card_click() {
    let mut app = TestAppContext::single();
    let duration = app.update(|cx| {
        Palette::Light.install(cx);
        cx.set_reduce_motion(false);
        cx.theme().motion_tokens().duration_fast
    });
    let clock = app.executor();
    let (card, window) = app.add_window_view(|_, _| ResultCard::default());
    let button = point(px(254.), px(154.));
    assert_eq!(hover_frame(window).1, 0.);
    window.simulate_mouse_move(button, None, Modifiers::default());
    assert_eq!(hover_frame(window).1, 0.);
    window.simulate_click(button, Modifiers::default());
    window.update(|_, cx| assert_eq!(card.read(cx).opens, 1));
    clock.advance_clock(duration);
    assert_eq!(hover_frame(window).1, 1.);
    window.simulate_click(button, Modifiers::default());
    window.update(|_, cx| {
        assert_eq!(card.read(cx).opens, 1);
        assert_eq!(card.read(cx).installs, 1);
    });
    app.quit();
}

#[cfg(feature = "test-support")]
struct CoverComparison;

#[cfg(feature = "test-support")]
impl Render for CoverComparison {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        v_flex()
            .w(px(280.))
            .child(instance_cover(None, cx))
            .child(project_cover(None, cx))
    }
}

#[cfg(feature = "test-support")]
#[test]
fn instance_and_project_covers_share_the_same_inset_corners() {
    let mut app = TestAppContext::single();
    app.update(|cx| Palette::Light.install(cx));
    let (_, window) = app.add_window_view(|_, _| CoverComparison);
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let scale = window.scale_factor();
        let mut covers = window
            .painted_quads()
            .into_iter()
            .filter(|quad| quad.bounds.size.width.as_f32() == 280. * scale)
            .filter(|quad| quad.bounds.size.height == px(160.).scale(scale))
            .filter(|quad| quad.content_mask.bounds.contains(&quad.bounds.origin))
            .map(|quad| (quad.bounds.top(), quad.corner_radii))
            .collect::<Vec<_>>();
        covers.sort_by(|a, b| a.0.as_f32().total_cmp(&b.0.as_f32()));
        covers.dedup();
        assert_eq!(covers.len(), 2);
        assert_ne!(covers[0].0, covers[1].0);
        for (_, corners) in covers {
            assert_eq!(corners.top_left, px(14.).scale(scale));
            assert_eq!(corners.top_right, corners.top_left);
            assert_eq!(corners.bottom_left, px(4.).scale(scale));
            assert_eq!(corners.bottom_right, corners.bottom_left);
        }
    });
    app.quit();
}
