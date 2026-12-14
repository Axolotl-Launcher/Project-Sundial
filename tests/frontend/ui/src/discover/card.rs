// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
#[cfg(feature = "test-support")]
use crate::{Context, Hsla, Render, Window, kit::TestAppContext, point};

#[test]
fn grid_cards_follow_the_reference_metrics() {
    assert_eq!((CARD_RADIUS, CARD_INSET), (px(19.), px(6.)));
    assert_eq!((COVER_HEIGHT, COVER_RADIUS), (px(158.), px(14.)));
    assert_eq!(
        (BADGE_SIZE, BADGE_RADIUS, BADGE_RING),
        (px(60.), px(16.), px(3.))
    );
    assert_eq!((PILL_HEIGHT, PILL_RADIUS), (px(36.), px(18.)));
}

#[test]
fn the_icon_and_action_straddle_the_cover_edge() {
    let cover_bottom = CARD_INSET + COVER_HEIGHT;
    let badge_top = cover_bottom - BADGE_OVERLAP;
    assert!(badge_top < cover_bottom && badge_top + BADGE_SIZE > cover_bottom);
    // The text starts below the part of the icon that hangs under the cover.
    assert!(CARD_BODY_TOP >= BADGE_SIZE - BADGE_OVERLAP);
    let pill_top = cover_bottom - PILL_HEIGHT / 2. - PILL_BOTTOM;
    assert!(pill_top < cover_bottom && pill_top + PILL_HEIGHT > cover_bottom);
}

#[cfg(feature = "test-support")]
struct ResultCard {
    selected: bool,
}

#[cfg(feature = "test-support")]
impl Render for ResultCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        div().child(project_card("result", self.selected, false, cx).size(px(80.)))
    }
}

#[cfg(feature = "test-support")]
#[test]
fn hovering_keeps_the_result_close_to_its_normal_or_selected_fill() {
    let mut app = TestAppContext::single();
    app.update(|cx| Palette::Dark.install(cx));
    let dark = Palette::Dark;
    let light = Palette::Light;
    for (palette, selected, expected) in [
        (dark, false, dark.colors().card),
        (dark, true, dark.colors().project_selected),
        (light, false, light.colors().card),
        (light, true, light.colors().project_selected),
    ] {
        let (_, test_window) = app.add_window_view(|_, _| ResultCard { selected });
        test_window.update(|window, cx| {
            palette.apply(cx);
            window.simulate_mouse_move(point(px(120.), px(40.)), cx);
            let rest = painted_card_fill(window, cx);
            assert_eq!(rest, Hsla::from(rgb(expected)));

            window.simulate_mouse_move(point(px(40.), px(40.)), cx);
            let hovered = painted_card_fill(window, cx);
            let tint = (hovered.l - rest.l) / (cx.theme().foreground.l - rest.l);
            assert!(
                (0.01..0.10).contains(&tint),
                "{palette:?}, selected={selected}: hover moved {:.1}% toward the text color",
                tint * 100.,
            );
        });
    }
    app.quit();
}

#[cfg(feature = "test-support")]
fn painted_card_fill(window: &mut Window, cx: &mut App) -> Hsla {
    window.draw(cx).clear(cx);
    window
        .painted_quads()
        .into_iter()
        .filter_map(|quad| quad.background.as_solid())
        .find(|fill| fill.a == 1.)
        .expect("the result card paints an opaque fill")
}
