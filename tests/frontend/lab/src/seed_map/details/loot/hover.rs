// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::seed_map::details::{
    Tab,
    projection::{Pins, Target, WIDTH},
    tests::{chamber_window, draw, trial},
};
use axlauncher_core::desktop::seed_map::structure::loot::{Loot, LootItem};
use gpui::{Modifiers, TestAppContext, point, px, size};

#[test]
fn container_hover_grows_in_place_and_clears_when_the_pointer_leaves() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = chamber_window(&app, trial(), None)?;
    window.update(|_, cx| panel.update(cx, |view, cx| view.show_pins(Pins::Containers, cx)));
    let modifiers = Modifiers::default();
    for width in [296., 640.] {
        window.simulate_resize(size(px(width), px(960.)));
        draw(&mut window);
        let preview = app.read(|cx| panel.read(cx).preview.get());
        let center = preview.center();
        let scale = preview.size.width / WIDTH as f32;
        let edge = center + point(scale * 5., px(0.));
        window.simulate_mouse_move(edge, None, modifiers);
        draw(&mut window);
        let square = window.debug_bounds("structure-hover-container").unwrap();
        assert!((square.center().x - center.x).abs() <= px(1.));
        assert!((square.center().y - center.y).abs() <= px(1.));
        assert!(square.size.width > scale * 11. && square.size.width < scale * 18.);
        assert!(window.debug_bounds("structure-pin-card").is_some());
        window.simulate_mouse_move(center + point(scale * 14., px(0.)), None, modifiers);
        draw(&mut window);
        assert!(window.debug_bounds("structure-hover-container").is_none());
        assert!(window.debug_bounds("structure-pin-card").is_none());
    }
    let center = app.read(|cx| panel.read(cx).preview.get().center());
    window.simulate_mouse_move(center, None, modifiers);
    draw(&mut window);
    window.simulate_click(center, modifiers);
    draw(&mut window);
    app.read(|cx| assert_eq!(panel.read(cx).tab, Tab::Loot));
    app.quit();
    Ok(())
}

#[test]
fn a_bottom_pin_shows_its_card_inside_the_narrowest_pane() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = chamber_window(&app, trial(), None)?;
    window.simulate_resize(size(px(296.), px(850.)));
    let loot = Loot {
        supported: true,
        estimated: true,
        items: (0..27)
            .map(|index| LootItem {
                id: format!("item_{index}"),
                count: 1,
                enchantments: vec![],
                effect: None,
                duration: None,
            })
            .collect(),
        ..Default::default()
    };
    window.update(|_, cx| {
        panel.update(cx, |view, cx| {
            view.loot.remember(&[(7, loot)]);
            view.orbit.pan[2] = -5.;
            view.show_pins(Pins::Containers, cx);
        })
    });
    draw(&mut window);
    let preview = app.read(|cx| panel.read(cx).preview.get());
    let near_bottom = point(
        preview.center().x,
        preview.top() + preview.size.height * 0.91,
    );
    for target in [Target::Container(7), Target::Landmark(1)] {
        window.simulate_mouse_move(near_bottom, None, Modifiers::default());
        draw(&mut window);
        app.read(|cx| assert_eq!(panel.read(cx).hover.unwrap().target, target));
        assert_eq!(
            window.debug_bounds("structure-hover-container").is_some(),
            matches!(target, Target::Container(_))
        );
        let card = window.debug_bounds("structure-pin-card").unwrap();
        assert!(
            card.left() >= preview.left() && card.right() <= preview.right(),
            "{card:?} in {preview:?}"
        );
        assert!(
            card.top() >= preview.top() && card.bottom() <= preview.bottom(),
            "{card:?} in {preview:?}"
        );
        window.update(|_, cx| panel.update(cx, |view, cx| view.show_pins(Pins::Landmarks(1), cx)));
        draw(&mut window);
        assert!(window.debug_bounds("structure-pin-card").is_none());
    }
    app.quit();
    Ok(())
}
