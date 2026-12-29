// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::seed_map::{Block, Part, structure::BlockShape};

fn pin_at(layout: &Layout, orbit: Orbit, at: [f32; 2]) -> Option<PinHit> {
    super::pin_at(&render(layout, orbit).hits, at)
}

#[test]
fn plan_depth_and_cut_follow_world_height() {
    let layout = Layout {
        parts: vec![Part {
            name: "test".into(),
            min: [0, 0, 0],
            max: [0, 1, 0],
            portal: false,
            eyes: None,
        }],
        blocks: vec![
            Block {
                at: [0, 1, 0],
                shape: BlockShape::Cube,
                color: [10, 20, 30],
                part: 0,
            },
            Block {
                at: [0, 0, 0],
                shape: BlockShape::Cube,
                color: [40, 50, 60],
                part: 0,
            },
        ],
        chests: vec![],
        relative_height: false,
        insight: axlauncher_core::desktop::seed_map::structure::Insight::default(),
        partial: false,
    };
    let center = |orbit| {
        let image = render(&layout, orbit).image;
        let index = ((HEIGHT / 2) * WIDTH + WIDTH / 2) as usize * 4;
        image.as_bytes(0).unwrap()[index..index + 4].to_vec()
    };
    let plan = Orbit {
        plan: true,
        ..Default::default()
    };
    assert_eq!(center(plan), [30, 20, 10, 255]);
    assert_eq!(
        center(Orbit {
            cut: Some(0),
            ..plan
        }),
        [60, 50, 40, 255]
    );
    assert_ne!(
        render(&layout, Orbit::default()).image.as_bytes(0),
        render(&layout, plan).image.as_bytes(0)
    );
}

fn room(name: &str, bottom: i32, top: i32) -> Part {
    Part {
        name: name.into(),
        min: [-5, bottom, -5],
        max: [5, top, 5],
        portal: false,
        eyes: None,
    }
}

#[test]
fn stacked_trial_rooms_cut_their_own_ceilings_and_interior_pieces() {
    let parts = [
        room("trial_chambers/chamber/assembly", -24, -9),
        room("trial_chambers/chamber/assembly/cover_1", -14, -11),
        room("trial_chambers/hallway/straight", -8, -1),
        room("trial_chambers/reward/vault", -5, -3),
        room("trial_chambers/reward/vault", 5, 7),
        room("bastion/treasure/big_air_full", 21, 61),
    ];
    assert_eq!(cutaway::ceilings(&parts), [-13, -13, -3, -3, i32::MAX, 31]);
}

#[test]
fn world_border_keeps_the_same_sub_block_projection_after_panning() {
    let mut layout = super::super::tests::fixture();
    let orbit = Orbit {
        zoom: 2.5,
        pan: [0.375, -1.125, 3.25],
        ..Orbit::for_structure(Feature::TrialChambers)
    };
    let center =
        |layout: &Layout| Projection::new(layout, orbit).project_offset(layout.parts[0].min, 0.5);
    let local = center(&layout);
    let part = &mut layout.parts[0];
    for position in [&mut part.min, &mut part.max] {
        position[0] += 29_999_984;
        position[2] -= 29_999_984;
    }
    for (near, far) in local.into_iter().zip(center(&layout)) {
        assert!((near - far).abs() < 0.001);
    }
}

#[test]
fn pin_selection_obeys_the_active_layer_slice_and_focused_piece() {
    let layout = super::super::tests::trial();
    let orbit = Orbit {
        plan: true,
        pins: Pins::Landmarks(1),
        ..Orbit::default()
    };
    let [x, y, _] = Projection::new(&layout, orbit).project_offset([0, 4, 0], 0.5);
    let at = [x, y];
    assert_eq!(
        pin_at(&layout, orbit, at).unwrap().target,
        Target::Landmark(1)
    );
    assert_eq!(
        pin_at(
            &layout,
            Orbit {
                pins: Pins::Off,
                ..orbit
            },
            at
        ),
        None
    );
    let containers = Orbit {
        pins: Pins::Containers,
        ..orbit
    };
    assert_eq!(
        pin_at(&layout, containers, at).unwrap().target,
        Target::Container(7)
    );
    assert!(
        pins(
            &layout,
            Orbit {
                cut: Some(3),
                ..containers
            }
        )
        .is_empty()
    );
    for filtered in [
        Orbit {
            focus: Some(0),
            ..orbit
        },
        Orbit {
            cut: Some(3),
            ..orbit
        },
    ] {
        let visible = pins(&layout, filtered);
        assert_eq!(visible.len(), 1);
        assert!(visible[0].selected);
        assert_eq!(visible[0].target, Target::Landmark(0));
    }
}

#[test]
fn overlapping_gravel_prefers_the_rare_find_and_keeps_its_hover_color() {
    let mut layout = super::super::tests::trial();
    layout.insight = serde_json::from_value(serde_json::json!({
        "pieces": [],
        "containers": [
            {"id": 9, "piece": 1, "type": "suspicious_gravel", "x":0,"y":4,"z":0, "table":"archaeology/trail_ruins_rare"},
            {"id": 2, "piece": 0, "type": "suspicious_gravel", "x":0,"y":0,"z":0, "table":"archaeology/trail_ruins_common"}
        ]
    })).unwrap();
    let mut orbit = Orbit {
        plan: true,
        pins: Pins::Containers,
        ..Orbit::default()
    };
    let [x, y, _] = Projection::new(&layout, orbit).project_offset([0, 4, 0], 0.5);
    let rare = pin_at(&layout, orbit, [x, y]).unwrap();
    assert_eq!(rare.target, Target::Container(9));
    assert_eq!(pins(&layout, orbit).last().unwrap().color, rare.color);
    orbit.pins = Pins::Rare;
    assert_eq!(pins(&layout, orbit).len(), 1);
    assert_eq!(pin_at(&layout, orbit, [x, y]), Some(rare));
    orbit.cut = Some(2);
    assert!(pin_at(&layout, orbit, [x, y]).is_none());
    orbit.pins = Pins::Containers;
    let common = pin_at(&layout, orbit, [x, y]).unwrap();
    assert_eq!(common.target, Target::Container(2));
    assert_ne!(common.color, rare.color);
}

#[test]
fn igloo_inventory_follows_the_rendered_basement_and_keeps_its_loot_id() {
    let mut layout = super::super::tests::trial();
    layout.parts[0].name = "igloo/bottom".into();
    layout.parts[1].name = "igloo/top".into();
    layout.insight = serde_json::from_value(serde_json::json!({
        "pieces": [],
        "containers": [{"id":36, "piece":9, "table":"chests/igloo_chest", "x":0, "z":0}]
    }))
    .unwrap();
    let mut orbit = Orbit {
        pins: Pins::Containers,
        focus: Some(0),
        ..Orbit::default()
    };
    let visible = pins(&layout, orbit);
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].at, [0, -2, 0]);
    assert_eq!(visible[0].target, Target::Container(36));
    orbit.focus = Some(1);
    assert!(pins(&layout, orbit).is_empty());
    orbit.focus = None;
    orbit.cut = Some(-3);
    assert!(pins(&layout, orbit).is_empty());
}

#[test]
fn orbit_keeps_screen_center_and_scale_for_irregular_layouts() {
    let mut layout = super::super::tests::fixture();
    layout.parts.push(Part {
        name: "wing".into(),
        min: [72, -29, -16],
        max: [91, -11, -6],
        portal: false,
        eyes: None,
    });
    let mut orbit = Orbit::for_structure(Feature::TrialChambers);
    orbit.zoom = 2.75;
    orbit.pan = panned(&layout, orbit, [49., -83.]);
    let start = Projection::new(&layout, orbit);
    for (yaw, pitch) in [(0., 0.), (1.2, -0.3), (-2.4, 1.5), (5.4, -1.5)] {
        let turn = Projection::new(
            &layout,
            Orbit {
                yaw,
                pitch,
                ..orbit
            },
        );
        assert_eq!(turn.scale, start.scale);
        assert_eq!(turn.center, start.center);
    }
}

fn assert_fixed_anchor(first: &Projection, second: &Projection, pointer: [f32; 2]) {
    let at_pointer = |camera: &Projection| -> [f64; 3] {
        let offset = camera.pan_delta(pointer);
        std::array::from_fn(|i| camera.center[i] + offset[i])
    };
    for (a, b) in at_pointer(first).into_iter().zip(at_pointer(second)) {
        assert!((a - b).abs() < 0.0001);
    }
}

#[test]
fn off_center_drag_keeps_the_visible_surface_at_the_view_center() -> gpui::Result<()> {
    use super::super::tests::{chamber_window, draw, trial};
    use gpui::{Modifiers, MouseButton, TestAppContext, point, px, size};

    let mut layout = trial();
    layout.parts.truncate(1);
    layout.parts[0].min = [-10, -5, -20];
    layout.parts[0].max = [10, 5, 20];
    // Both blocks project to the middle after panning. Only the near face is visible.
    layout.blocks[0].at = [2, 0, 15];
    layout.blocks.push(Block {
        at: [2, 0, -10],
        ..layout.blocks[0]
    });
    let app = TestAppContext::single();
    let (mut window, panel) = chamber_window(&app, layout, None)?;
    window.simulate_resize(size(px(420.), px(920.)));
    window.update(|_, cx| {
        panel.update(cx, |view, cx| {
            view.orbit = Orbit {
                pan: [2., 0., 0.],
                zoom: 4.,
                pins: Pins::Off,
                ..Orbit::facing(0., 0.)
            };
            view.redraw(cx);
        });
    });
    draw(&mut window);
    let camera = || {
        app.read(|cx| {
            let view = panel.read(cx);
            Projection::new(view.layout.as_deref().unwrap(), view.orbit)
        })
    };
    let start = app.read(|cx| panel.read(cx).preview.get().center()) + point(px(90.), px(-30.));
    let scale = camera().scale;
    let modifiers = Modifiers::default();
    window.simulate_mouse_down(start, MouseButton::Left, modifiers);
    for (x, y) in [(42., 0.), (-20., 19.), (4., -32.)] {
        window.simulate_mouse_move(start + point(px(x), px(y)), MouseButton::Left, modifiers);
        draw(&mut window);
        let view = camera();
        assert_eq!(view.scale, scale);
        for (a, b) in view.center.into_iter().zip([2.5, 0.5, 16.]) {
            assert!((a - b).abs() < 0.001, "pivot {:?}", view.center);
        }
    }
    window.simulate_mouse_up(start, MouseButton::Left, modifiers);
    app.quit();
    Ok(())
}

#[test]
fn dragging_after_pan_and_wheel_zoom_orbits_the_new_screen_center() -> gpui::Result<()> {
    use super::super::tests::{chamber_window, draw, trial};
    use gpui::{Modifiers, MouseButton, ScrollDelta, ScrollEvent, TestAppContext, point, px, size};

    let app = TestAppContext::single();
    let (mut window, panel) = chamber_window(&app, trial(), None)?;
    window.simulate_resize(size(px(640.), px(900.)));
    window.update(|_, cx| {
        panel.update(cx, |view, cx| {
            view.orbit.plan = false;
            view.redraw(cx);
        });
    });
    draw(&mut window);
    let camera = || {
        app.read(|cx| {
            let view = panel.read(cx);
            Projection::new(view.layout.as_deref().unwrap(), view.orbit)
        })
    };
    let bounds = app.read(|cx| panel.read(cx).preview.get());
    let start = bounds.center() + point(px(70.), px(-36.));
    let modifiers = Modifiers::default();
    let home = camera();
    let end = start + point(px(48.), px(24.));
    window.simulate_mouse_down(start, MouseButton::Right, modifiers);
    window.simulate_mouse_move(end, MouseButton::Right, modifiers);
    window.simulate_mouse_up(end, MouseButton::Right, modifiers);
    draw(&mut window);
    let panned = camera();
    assert_eq!(panned.scale, home.scale);
    assert_ne!(panned.center, home.center);
    window.simulate_event(ScrollEvent {
        position: start,
        delta: ScrollDelta::Lines(point(0., 2.)),
        ..Default::default()
    });
    draw(&mut window);
    let before = camera();
    assert!(before.scale > panned.scale);
    let ratio = WIDTH as f32 / f32::from(bounds.size.width);
    assert_fixed_anchor(&panned, &before, [70. * ratio, -36. * ratio]);
    window.simulate_mouse_down(start, MouseButton::Left, modifiers);
    for delta in [(81., 0.), (-57., 41.), (96., -95.)] {
        let at = start + point(px(delta.0), px(delta.1));
        window.simulate_mouse_move(at, MouseButton::Left, modifiers);
        draw(&mut window);
        let rotated = camera();
        assert_ne!(rotated.axes, before.axes);
        assert_eq!(rotated.center, before.center);
        assert_eq!(rotated.scale, before.scale);
    }
    window.simulate_mouse_up(end, MouseButton::Left, modifiers);
    draw(&mut window);
    assert_eq!(camera().center, before.center);
    assert_eq!(camera().scale, before.scale);
    app.quit();
    Ok(())
}
