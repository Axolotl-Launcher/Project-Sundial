// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn navigation_keeps_the_material_visible_while_hovered_pressed_and_selected() -> gpui::Result<()> {
    with_shell(|app, window, _| {
        window.simulate_resize(size(px(1600.), px(760.)));
        for palette in [Palette::Dark, Palette::Light] {
            app.update(|cx| palette.apply(cx));
            check_menu_press(window, true);
            check_menu_press(window, false);
        }
    })
}

fn check_menu_press(window: &mut VisualTestContext, top: bool) {
    position(window, top);
    if top {
        let caption = bounds(window, "navigate-settings-caption");
        let settings = bounds(window, "navigate-settings");
        assert_eq!(caption.center().y, settings.center().y + px(2.));
    }
    for _ in 0..2 {
        check_press(window, Page::Settings, top);
        check_press(window, Page::Home, top);
        click(window, "navigation-labels");
    }
}

fn check_press(window: &mut VisualTestContext, page: Page, top: bool) {
    let target = element_bounds(window, page.navigation_id());
    let position = target.center();
    hover_point(window, position);
    assert_navigation_material(window, target, top, false);
    window.simulate_event(MouseDownEvent {
        position,
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    });
    assert_navigation_material(window, target, top, page == Page::Settings);
    window.simulate_event(MouseUpEvent {
        position: point(px(400.), px(390.)),
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    });
    assert_navigation_material(window, target, top, false);
}

fn assert_navigation_material(
    window: &mut VisualTestContext,
    target: Bounds<Pixels>,
    top: bool,
    selected_pressed: bool,
) {
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        let area = target.scale(w.scale_factor());
        let covered = w.painted_quads().into_iter().any(|quad| {
            quad.bounds.contains(&area.center())
                && quad.bounds.size.width <= area.size.width
                && quad.bounds.size.height <= area.size.height
                && quad.background.as_solid().is_some_and(|color| color.a > 0.)
        });
        assert!(!covered, "navigation painted a background at {target:?}");
    });
    if top {
        assert_underline(window, Page::Settings);
    } else {
        let alpha = if selected_pressed { 0.72 } else { 1. };
        let active = bounds(window, "navigate-settings");
        let mark = bounds(window, "sidebar-selection");
        assert_eq!(mark.size.width, px(3.));
        assert_eq!(mark.center().y, active.center().y);
        assert_eq!(mark.left(), active.left());
        window.update(|w, cx| {
            let color = w
                .painted_quads()
                .into_iter()
                .filter(|q| q.bounds == mark.scale(w.scale_factor()))
                .filter_map(|q| q.background.as_solid())
                .find(|color| color.a > 0.)
                .expect("visible sidebar selection");
            assert_eq!(color, cx.theme().ring.opacity(alpha));
        });
    }
}
