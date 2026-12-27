// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::seed_map::{Feature, Part};
use axlauncher_ui::{Palette, WindowOptions, kit, px, size};
use gpui::{TestAppContext, VisualTestContext};

pub(super) fn fixture() -> Layout {
    Layout {
        parts: vec![Part {
            name: "SHPR".into(),
            min: [-16, 20, 25],
            max: [-4, 28, 42],
            portal: true,
            eyes: Some(2),
        }],
        blocks: Vec::new(),
        chests: vec![[-12, 37]],
        partial: false,
        relative_height: true,
        insight: axlauncher_core::desktop::seed_map::structure::Insight::default(),
    }
}

#[test]
fn inspector_draws_both_modes_projects_into_map_and_closes() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (handle, lab) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| SeedMap::new(window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    let marker = Marker {
        kind: Feature::Stronghold,
        at: [-16, 25],
        ship: None,
    };
    let panel = window.update(|window, cx| {
        let inputs = lab.update(cx, |map, cx| map.inspector_inputs(marker, cx));
        let panel = cx.new(|cx| Inspector::pending(inputs, marker, None, cx));
        lab.update(cx, |map, cx| {
            map.bind_inspector(panel.clone(), window, cx);
            cx.notify();
        });
        panel.update(cx, |panel, cx| panel.loaded(Ok(fixture()), cx));
        panel
    });
    window.run_until_parked();
    let first = window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let first = panel.read(cx).image.clone().unwrap();
        panel.update(cx, |panel, cx| {
            panel.orbit.plan = true;
            panel.toggle_overlay(cx);
            panel.redraw(cx);
        });
        first
    });
    window.run_until_parked();
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        assert_eq!(lab.read(cx).camera.center, [-16., 25.]);
        assert_ne!(
            panel.read(cx).image.as_ref().unwrap().as_bytes(0),
            first.as_bytes(0)
        );
        panel.update(cx, |panel, cx| panel.close(cx));
    });
    window.run_until_parked();
    window.update(|_, cx| {
        assert!(lab.read(cx).details.is_none());
    });
    app.quit();
    Ok(())
}

pub(super) fn trial() -> Layout {
    let part = |y| Part {
        name: "trial_chambers/chamber/assembly".into(),
        min: [-5, y, -5],
        max: [5, y + 5, 5],
        portal: false,
        eyes: None,
    };
    Layout {
        parts: vec![part(-3), part(3)],
        blocks: vec![axlauncher_core::desktop::seed_map::Block {
            at: [0, -2, 0],
            color: [147, 101, 50],
            part: 0,
        }],
        chests: Vec::new(),
        partial: false,
        relative_height: false,
        insight: serde_json::from_value(serde_json::json!({
            "pieces": [],
            "containers": [{"id":7, "piece":1, "type":"decorated_pot", "x":0,"y":4,"z":0}],
            "markers": [
                {"type":"vault", "piece":0, "x":0,"y":0,"z":0},
                {"type":"ominous_vault", "piece":1, "x":0,"y":5,"z":0}
            ]
        }))
        .unwrap(),
    }
}

pub(super) fn draw(window: &mut VisualTestContext) {
    window.run_until_parked();
    window.update(|w, cx| w.draw(cx).clear(cx));
}

fn press(window: &mut VisualTestContext, id: &'static str) {
    let center = window.update(|w, _| {
        let path = axlauncher_ui::ElementId::from(id);
        let nodes = axlauncher_ui::accessibility_snapshots(w);
        nodes
            .iter()
            .find(|node| node.path().last() == Some(&path))
            .unwrap_or_else(|| panic!("missing {id}"))
            .bounds()
            .center()
    });
    window.simulate_click(center, gpui::Modifiers::default());
    draw(window);
}

pub(super) fn chamber_window(
    app: &TestAppContext,
    layout: Layout,
    initial_focus: Option<usize>,
) -> gpui::Result<(VisualTestContext, Entity<Inspector>)> {
    let (handle, panel) = axlauncher_ui::test_window!(app, move |cx| {
        kit::init(cx);
        cx.set_reduce_motion(true);
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            let map = cx.new(|cx| SeedMap::new(window, cx));
            let marker = Marker {
                kind: Feature::TrialChambers,
                at: [0, 0],
                ship: None,
            };
            let inputs = map.update(cx, |map, cx| map.inspector_inputs(marker, cx));
            cx.new(|cx| {
                let mut panel = Inspector::pending(inputs, marker, None, cx);
                panel.orbit.plan = true;
                panel.focus_quietly(initial_focus, cx);
                panel.loaded(Ok(layout), cx);
                panel
            })
        })
    })?;
    Ok((VisualTestContext::from_window(handle, app), panel))
}

#[test]
fn chamber_inspector_cycles_points_and_opens_the_clicked_inventory() -> gpui::Result<()> {
    use projection::{Mode, Pins};
    let app = TestAppContext::single();
    let (mut window, panel) = chamber_window(&app, trial(), None)?;
    window.simulate_resize(size(px(420.), px(880.)));
    draw(&mut window);
    let pins = || app.read(|cx| panel.read(cx).orbit.pins);
    assert_eq!(pins(), Pins::Off);
    app.read(|cx| assert_eq!(panel.read(cx).orbit.mode, Mode::Cutaway));
    press(&mut window, "seed-map.preview.landmarks");
    assert_eq!(pins(), Pins::Landmarks(0));
    press(&mut window, "seed-map.jigsaw.next");
    assert_eq!(pins(), Pins::Landmarks(1));
    press(&mut window, "seed-map.jigsaw.next");
    assert_eq!(pins(), Pins::Landmarks(0));
    press(&mut window, "seed-map.jigsaw.previous");
    assert_eq!(pins(), Pins::Landmarks(1));
    press(&mut window, "seed-map.preview.chest-xray");
    assert_eq!(pins(), Pins::Containers);
    let center = app.read(|cx| panel.read(cx).preview.get().center());
    window.simulate_click(center, gpui::Modifiers::default());
    draw(&mut window);
    app.read(|cx| assert_eq!(panel.read(cx).tab, Tab::Loot));
    app.quit();
    Ok(())
}

fn long_trial() -> Layout {
    let mut layout = trial();
    layout.parts.extend((2..300).map(|x| Part {
        name: "trial_chambers/hallway/straight".into(),
        min: [x, 0, -4],
        max: [x, 3, 4],
        portal: false,
        eyes: None,
    }));
    layout
}

#[test]
fn pending_map_selection_is_visible_after_loading_and_expanding() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = chamber_window(&app, long_trial(), Some(179))?;
    let tall = size(px(420.), px(920.));
    let check_selected_row = || {
        app.read(|cx| {
            let view = panel.read(cx);
            let row = view
                .part_scroll
                .bounds_for_item(180)
                .expect("selected row on screen");
            assert!(row.top() >= view.preview.get().bottom() && row.bottom() <= tall.height);
        });
    };
    window.simulate_resize(tall);
    draw(&mut window);
    check_selected_row();

    window.simulate_resize(size(px(310.), px(400.)));
    draw(&mut window);
    draw(&mut window);
    app.read(|cx| {
        let view = panel.read(cx);
        assert!(view.compact);
        assert_eq!(view.orbit.focus, Some(179));
        assert_eq!(view.part_scroll.logical_scroll_top().item_ix, 0);
    });

    window.simulate_resize(tall);
    draw(&mut window);
    draw(&mut window);
    check_selected_row();
    app.quit();
    Ok(())
}

#[test]
fn long_part_list_follows_map_focus_and_keeps_the_preview_reachable() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = chamber_window(&app, long_trial(), None)?;
    window.simulate_resize(size(px(420.), px(920.)));
    draw(&mut window);
    let scroll = app.read(|cx| panel.read(cx).part_scroll.clone());
    assert_eq!(scroll.item_count(), 302);
    assert!(scroll.bounds_for_item(240).is_none());
    window.update(|_, cx| {
        panel.update(cx, |view, cx| view.focus_quietly(Some(239), cx));
    });
    draw(&mut window);
    let row = scroll.bounds_for_item(240).expect("selected row on screen");
    let preview = app.read(|cx| panel.read(cx).preview.get());
    assert!(row.top() >= preview.bottom() && row.bottom() <= px(920.));
    window.simulate_click(row.center(), gpui::Modifiers::default());
    draw(&mut window);
    app.read(|cx| assert_eq!(panel.read(cx).orbit.focus, None));

    window.simulate_resize(size(px(310.), px(400.)));
    draw(&mut window);
    draw(&mut window);
    app.read(|cx| assert!(panel.read(cx).compact));
    scroll.scroll_to(axlauncher_ui::ListOffset {
        item_ix: 180,
        offset_in_item: px(0.),
    });
    draw(&mut window);
    let row = scroll.bounds_for_item(180).expect("scrolled row on screen");
    window.simulate_click(row.center(), gpui::Modifiers::default());
    draw(&mut window);
    app.read(|cx| assert_eq!(panel.read(cx).orbit.focus, Some(179)));
    assert_eq!(scroll.logical_scroll_top().item_ix, 0);
    assert!(app.read(|cx| panel.read(cx).preview.get().top()) < px(400.));
    app.quit();
    Ok(())
}

#[test]
fn preview_uses_the_full_pane_at_both_heights() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = chamber_window(&app, trial(), None)?;
    window.update(|_, cx| {
        panel.update(cx, |view, cx| {
            view.orbit.plan = false;
            view.redraw(cx);
        })
    });
    for (width, height) in [
        (296., 850.),
        (420., 920.),
        (420., 600.),
        (640., 650.),
        (640., 1050.),
        (820., 900.),
    ] {
        window.simulate_resize(size(px(width), px(height)));
        draw(&mut window);
        draw(&mut window);
        app.read(|cx| {
            let view = panel.read(cx);
            let rect = view.preview.get();
            let viewport_width = f32::from(rect.size.width);
            assert!(
                viewport_width >= width - 28.,
                "{rect:?} in {width}×{height}"
            );
            assert!((f32::from(rect.size.height) * 4. / 3. - viewport_width).abs() < 1.);
            assert!(
                rect.top() >= px(0.) && rect.bottom() <= px(height),
                "{rect:?}"
            );
        });
    }
    app.quit();
    Ok(())
}
