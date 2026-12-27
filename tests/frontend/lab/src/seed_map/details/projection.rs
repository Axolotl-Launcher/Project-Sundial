// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::seed_map::{Block, Part};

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
                color: [10, 20, 30],
                part: 0,
            },
            Block {
                at: [0, 0, 0],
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
        let image = render(&layout, orbit);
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
        render(&layout, Orbit::default()).as_bytes(0),
        render(&layout, plan).as_bytes(0)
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
    assert_eq!(pin_at(&layout, orbit, at), Some(Target::Landmark(1)));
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
    assert_eq!(pin_at(&layout, containers, at), Some(Target::Container(7)));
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
