// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn rail_width(window: &mut VisualTestContext) -> Pixels {
    find_element_bounds(window, "main-sidebar").map_or(Pixels::ZERO, |rail| rail.size.width)
}

#[test]
fn the_last_and_first_sidebar_pixels_animate_in_both_directions() -> gpui::Result<()> {
    with_shell(|app, window, _| {
        position(window, false);
        check_round_trip(app, window, px(72.));
        app.update(crate::enable_reduced_motion);
        click(window, "navigation-labels");
        check_round_trip(app, window, px(56.));
    })
}

fn check_round_trip(app: &TestAppContext, window: &mut VisualTestContext, width: Pixels) {
    app.update(crate::enable_standard_balanced_motion);
    let closing = sample_rail(app, window, true);
    let opening = sample_rail(app, window, false);
    assert_eq!(closing.first(), Some(&width));
    assert_eq!(closing.last(), Some(&Pixels::ZERO));
    assert_eq!(opening.first(), Some(&Pixels::ZERO));
    assert_eq!(opening.last(), Some(&width));
    assert!(closing.windows(2).all(|w| w[1] <= w[0]), "{closing:?}");
    assert!(opening.windows(2).all(|w| w[1] >= w[0]), "{opening:?}");
    for samples in [closing, opening] {
        assert!(
            samples.iter().any(|&w| w > Pixels::ZERO && w < px(4.)),
            "{samples:?}"
        );
    }
}

fn sample_rail(app: &TestAppContext, window: &mut VisualTestContext, top: bool) -> Vec<Pixels> {
    position(window, top);
    let mut samples = vec![rail_width(window)];
    for _ in 0..32 {
        app.executor().advance_clock(Duration::from_millis(8));
        samples.push(rail_width(window));
    }
    samples
}

#[test]
fn settings_columns_track_the_visible_rail_during_a_reversal() -> gpui::Result<()> {
    with_shell(|app, window, _| {
        position(window, false);
        app.update(crate::enable_standard_balanced_motion);
        position(window, true);
        motion::advance(app, window, 88);
        let middle = rail_width(window);
        assert!(middle > Pixels::ZERO && middle < px(72.));
        check_columns(window);
        position(window, false);
        assert_eq!(rail_width(window), middle);
        motion::advance(app, window, 44);
        check_columns(window);
        motion::advance(app, window, 300);
        assert_eq!(rail_width(window), px(72.));
        check_columns(window);
    })
}

fn check_columns(window: &mut VisualTestContext) {
    let width = rail_width(window);
    let nav = bounds(window, "settings-sidebar");
    let heading = bounds(window, "settings-heading");
    let combined = nav.size.width + heading.size.width;
    let inset = window.update(|w, cx| PageLayout::new(w, cx).inset());
    assert!((nav.left() - width - inset).abs() <= px(1.));
    assert!(
        (nav.size.width - combined * 0.3).abs() <= px(1.),
        "{width:?} {nav:?} {heading:?}"
    );
}
