// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::seed_map::details::{
    projection::{Pins, Target},
    tests::{chamber_window, draw, trial},
};
use axlauncher_core::desktop::seed_map::structure::loot::{Loot, LootItem};
use gpui::{Modifiers, TestAppContext, point, px, size};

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
            view.remember(&[(7, loot)]);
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
