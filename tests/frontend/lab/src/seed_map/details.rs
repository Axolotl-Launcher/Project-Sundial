// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::seed_map::{Feature, Part, structure::BlockShape};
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
fn inspector_draws_both_modes_without_moving_the_map_and_closes() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (handle, lab) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| SeedMap::new(window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    let camera = app.read(|cx| lab.read(cx).camera);
    let marker = Marker {
        kind: Feature::Stronghold,
        at: [-16, 25],
        ship: None,
    };
    let panel = window.update(|window, cx| {
        let inputs = lab.update(cx, |map, cx| map.inspector_inputs(marker, cx));
        let panel = cx.new(|cx| Inspector::pending(inputs, marker, None, None, cx));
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
        let first = panel.read(cx).frame.as_ref().unwrap().image.clone();
        panel.update(cx, |panel, cx| {
            panel.orbit.plan = true;
            panel.redraw(cx);
        });
        first
    });
    window.run_until_parked();
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        assert_eq!(lab.read(cx).camera.center, camera.center);
        assert_eq!(lab.read(cx).camera.scale, camera.scale);
        assert_ne!(
            panel.read(cx).frame.as_ref().unwrap().image.as_bytes(0),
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
            shape: BlockShape::Cube,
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
    let center = crate::seed_map::tests::map_button(window, id).center();
    window.simulate_click(center, gpui::Modifiers::default());
    draw(window);
}

pub(super) fn chamber_window(
    app: &TestAppContext,
    layout: Layout,
    initial_focus: Option<usize>,
) -> gpui::Result<(VisualTestContext, Entity<Inspector>)> {
    source_window(app, layout, initial_focus, None)
}

pub(super) fn source_window(
    app: &TestAppContext,
    layout: Layout,
    initial_focus: Option<usize>,
    area_source: Option<u32>,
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
                let mut panel = Inspector::pending(inputs, marker, area_source, None, cx);
                panel.orbit.plan = true;
                panel.focus_quietly(initial_focus, window, cx);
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

fn height_slider(window: &mut VisualTestContext) -> (gpui::Bounds<Pixels>, i32) {
    window.update(|w, cx| {
        let nodes = axlauncher_ui::accessibility_snapshots(w);
        let slider = nodes
            .iter()
            .find(|n| n.role() == Some(gpui::Role::Slider))
            .unwrap();
        assert_eq!(
            slider.label(),
            Some(crate::i18n::tr(cx, "seed-map.preview.slice-height"))
        );
        assert!(slider.visible());
        let track = slider.bounds();
        assert!(track.right() >= w.viewport_size().width - px(28.));
        (track, slider.numeric_value().unwrap() as i32)
    })
}

#[test]
fn height_slider_slices_while_dragging_and_resets_with_the_preview() -> gpui::Result<()> {
    use gpui::{Modifiers, MouseButton, point};

    let app = TestAppContext::single();
    let (mut window, panel) = chamber_window(&app, trial(), None)?;
    let cut = || app.read(|cx| panel.read(cx).orbit.cut);
    let visible = || {
        app.read(|cx| {
            let image = &panel.read(cx).frame.as_ref().unwrap().image;
            image
                .as_bytes(0)
                .unwrap()
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] != 0)
        })
    };
    window.simulate_resize(size(px(296.), px(850.)));
    draw(&mut window);
    let (track, top) = height_slider(&mut window);
    assert_eq!(top, 8);
    let start = track.center();
    let bottom = point(track.left() + px(1.), start.y);
    let modifiers = Modifiers::default();
    window.simulate_mouse_down(start, MouseButton::Left, modifiers);
    window.simulate_mouse_move(start - point(px(12.), px(0.)), MouseButton::Left, modifiers);
    window.simulate_mouse_move(bottom, MouseButton::Left, modifiers);
    draw(&mut window);
    assert_eq!(cut(), Some(-3));
    assert_eq!(height_slider(&mut window).1, -3);
    assert!(!visible());
    window.simulate_mouse_up(bottom, MouseButton::Left, modifiers);
    window.simulate_keystrokes("right");
    draw(&mut window);
    assert_eq!(cut(), Some(-2));
    assert!(visible());
    press(&mut window, "structure-fit");
    assert_eq!(cut(), None);
    assert_eq!(height_slider(&mut window).1, top);

    window.simulate_resize(size(px(420.), px(920.)));
    draw(&mut window);
    let (wide, _) = height_slider(&mut window);
    window.simulate_click(wide.center(), modifiers);
    draw(&mut window);
    assert!(cut().is_some());
    window.update(|window, cx| {
        panel.update(cx, |view, cx| view.focus_quietly(Some(1), window, cx));
    });
    draw(&mut window);
    assert_eq!(cut(), None);
    assert_eq!(height_slider(&mut window).1, top);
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
    window.update(|window, cx| {
        panel.update(cx, |view, cx| view.focus_quietly(Some(239), window, cx));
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
        window.update(|window, cx| {
            let view = panel.read(cx);
            let rect = view.preview.get();
            let thumb = kit::base::test_support::find(window, &[], &("slider-thumb", 0_u32).into())
                .expect("height slider at its maximum")
                .bounds();
            let clears_scrollbar =
                rect.right() - thumb.right() >= axlauncher_ui::Scrollbar::width();
            assert_eq!(clears_scrollbar, view.compact, "{thumb:?} in {rect:?}");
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
