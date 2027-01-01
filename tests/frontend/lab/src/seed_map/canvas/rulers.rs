// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn the_ruler_previews_the_second_point_without_opening_an_unrelated_popup() -> gpui::Result<()> {
    let app = gpui::TestAppContext::single();
    let (mut window, panel) = crate::seed_map::tests::map_window(&app, true)?;
    let ruler = crate::seed_map::tests::map_button(&mut window, "map-ruler").center();
    let center = app.read(|cx| panel.read(cx).camera.bounds.center());
    let end = center + point(px(-3.), px(4.));
    let modifiers = gpui::Modifiers::default();
    window.simulate_click(ruler, modifiers);
    window.simulate_click(center, modifiers);
    window.simulate_mouse_move(end, None, modifiers);
    app.read(|cx| {
        let map = panel.read(cx);
        assert_eq!(map.measurement(), Some([[0, 0], [-12, 16]]));
        assert!(map.measurement_label(cx).unwrap().contains("20"));
        assert!(map.pin.is_none());
    });
    window.simulate_click(end, modifiers);
    window.simulate_mouse_move(center, None, modifiers);
    app.read(|cx| assert_eq!(panel.read(cx).measurement(), Some([[0, 0], [-12, 16]])));
    window.simulate_keystrokes("escape");
    app.read(|cx| assert!(panel.read(cx).measurement().is_none()));
    app.quit();
    Ok(())
}

#[test]
fn edge_ticks_span_the_view_or_center_in_bands() {
    assert_eq!(ticks(-100., 400., 5, false), vec![-100, 0, 100, 200, 300]);
    assert_eq!(ticks(0., 300., 3, true), vec![50, 150, 250]);
}

#[test]
fn short_and_narrow_rulers_avoid_the_controls_and_share_the_map_center() {
    assert_eq!(x_positions(482., true), [241]);
    assert_eq!(z_positions(198., true, 96.), [99]);
    assert!(z_positions(150., true, 96.).is_empty());
    for width in [320., 420., 768., 1120., 2450.] {
        let marks = x_positions(width, false);
        assert!(marks.contains(&((width / 2.) as i64)));
        assert!(marks.windows(2).all(|p| p[1] - p[0] >= 94));
    }
    for height in [270., 320., 414., 632., 1100.] {
        let marks = z_positions(height, false, 96.);
        assert!(marks.iter().all(|&v| v >= 190 && v as f32 <= height - 96.));
        assert!(marks.windows(2).all(|p| p[1] - p[0] >= 52));
    }
}
