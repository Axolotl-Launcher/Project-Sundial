// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::seed_map::details::{
    Tab,
    projection::{PinHit, Pins, Target, WIDTH},
    tests::{chamber_window, draw, trial},
};
use axlauncher_core::desktop::seed_map::structure::loot::{Loot, LootItem};
use gpui::{Bounds, Modifiers, TestAppContext, point, px, size};

#[test]
fn a_connector_near_a_corner_starts_at_the_square_or_diamond_outline() {
    let pin = point(px(4.), px(4.));
    let card = Bounds::new(point(px(36.), px(8.)), size(px(272.), px(92.)));
    for target in [Target::Container(7), Target::Landmark(1)] {
        let hit = PinHit {
            target,
            color: 0xffbd28,
            center: [4., 4.],
            selected: true,
        };
        let radius = px(hit.radius() as f32 + 0.5);
        let [start, end] = super::connector(hit, pin, radius, card);
        let delta = start - pin;
        let extent = match target {
            Target::Container(_) => delta.x.max(delta.y),
            Target::Landmark(_) => delta.x + delta.y,
        };
        assert!((extent - radius).abs() < px(0.01));
        assert!(end.x > start.x && end.y > start.y);
        assert!(card.contains(&end));
    }
}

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
        let card = window.debug_bounds("structure-pin-card").unwrap();
        assert!(!card.intersects(&square), "{card:?} covers {square:?}");
        assert!(
            card.dilate(px(40.)).contains(&center),
            "{card:?} far from {center:?}"
        );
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

fn full_inventory() -> Loot {
    Loot {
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
    }
}

#[test]
fn inventory_arrival_and_resizing_keep_the_card_next_to_the_same_pin() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = chamber_window(&app, trial(), None)?;
    window.simulate_resize(size(px(296.), px(960.)));
    window.update(|_, cx| panel.update(cx, |view, cx| view.show_pins(Pins::Containers, cx)));
    draw(&mut window);
    let center = app.read(|cx| panel.read(cx).preview.get().center());
    window.simulate_mouse_move(center, None, Modifiers::default());
    draw(&mut window);
    let caption = window.debug_bounds("structure-pin-card").unwrap();
    window.update(|_, cx| {
        panel.update(cx, |view, cx| {
            view.hover_loaded(Ok(vec![(7, full_inventory())]), cx)
        })
    });
    draw(&mut window);
    let compact = window.debug_bounds("structure-pin-card").unwrap();
    let square = window.debug_bounds("structure-hover-container").unwrap();
    assert!(compact.size.height > caption.size.height);
    assert!(
        !compact.dilate(px(8.)).intersects(&square),
        "{compact:?} over {square:?}"
    );
    assert!(compact.dilate(px(40.)).contains(&center));

    window.simulate_resize(size(px(640.), px(960.)));
    draw(&mut window);
    let preview = app.read(|cx| panel.read(cx).preview.get());
    window.simulate_mouse_move(preview.center(), None, Modifiers::default());
    draw(&mut window);
    let card = window.debug_bounds("structure-pin-card").unwrap();
    let square = window.debug_bounds("structure-hover-container").unwrap();
    assert!(
        (square.center() - preview.center()).magnitude() < 2.,
        "{square:?} in {preview:?}"
    );
    assert!(card.size.height > compact.size.height);
    assert!((card.center().y - square.center().y).abs() <= px(1.));
    assert!(card.left() > square.right() || card.right() < square.left());
    assert!(card.dilate(px(40.)).contains(&square.center()));
    app.quit();
    Ok(())
}

#[test]
fn a_bottom_pin_shows_its_card_inside_the_narrowest_pane() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = chamber_window(&app, trial(), None)?;
    window.simulate_resize(size(px(296.), px(850.)));
    let loot = full_inventory();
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
        assert!(card.bottom() < near_bottom.y);
        assert!(
            card.bottom() >= near_bottom.y - px(40.),
            "{card:?} far from {near_bottom:?}"
        );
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
