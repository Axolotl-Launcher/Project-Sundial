// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::seed_map::panels::Nearby;

#[test]
fn cancelling_a_lookup_rejects_late_progress() {
    let mut state = Nearby {
        open: true,
        ..Nearby::default()
    };
    let query = NearbySearch::new(Feature::Mansion, [0, 0], 16384);
    assert!(state.update(0, &query, None));
    assert!(state.progress.is_some());
    state.cancel();
    assert!(!state.update(0, &query, Some(QueryError::Unavailable)));
    assert!(state.error.is_none());
    state.close();
    assert!(!state.update(state.generation, &query, Some(QueryError::Unavailable)));
}

use crate::seed_map::{
    Dimension,
    tests::{map_button, map_window},
};
use gpui::{Modifiers, TestAppContext, px, size};

fn prepare(map: &mut SeedMap, cx: &mut Context<'_, SeedMap>) {
    let world = map.configured_world(map.dimension, cx).unwrap();
    map.activate_world(world, cx);
    map.camera.move_to([-12.25, 300.5]);
    map.camera.scale = 64.;
    cx.notify();
}

#[test]
fn passing_over_rows_never_activates_their_layers_or_moves_the_map() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = map_window(&app, true)?;
    window.simulate_resize(size(px(1320.), px(940.)));
    let hits = [[608, 32], [-3280, 1216]].map(|at| Marker {
        kind: Feature::TrailRuins,
        at,
        ship: None,
    });
    window.update(|window, cx| {
        panel.update(cx, |map, cx| {
            prepare(map, cx);
            map.camera.scale = 1.5;
            map.pin = Some([123, -456]);
            map.open_nearby(Some(Feature::TrailRuins), window, cx);
            map.chrome.nearby.hits = hits.to_vec();
            cx.notify();
        });
    });
    for (index, marker) in hits.into_iter().enumerate() {
        let row = map_button(&mut window, ("map-nearby-result", index));
        window.simulate_mouse_move(row.center(), None, Modifiers::default());
        window.run_until_parked();
        app.read(|cx| {
            let map = panel.read(cx);
            assert_eq!(map.chrome.nearby.preview, Some(marker));
            assert_eq!(map.pin, Some([123, -456]));
            assert!(!map.layers.contains(Feature::TrailRuins));
            assert_eq!(map.camera.center, [-12.25, 300.5]);
            assert_eq!(map.camera.scale, 1.5);
        });
    }
    let close = map_button(&mut window, "map-nearby-close");
    window.simulate_mouse_move(close.center(), None, Modifiers::default());
    app.read(|cx| assert_eq!(panel.read(cx).chrome.nearby.preview, None));
    app.quit();
    Ok(())
}

#[test]
fn a_delayed_leave_cannot_clear_the_next_bearing_or_reopen_a_cancelled_search() {
    let [a, b] = [[-3440, 96], [48, 2944]].map(|at| Marker {
        kind: Feature::Outpost,
        at,
        ship: None,
    });
    let mut state = Nearby {
        open: true,
        hits: vec![a, b],
        ..Nearby::default()
    };
    assert!(state.hover(0, a, true));
    assert!(state.hover(0, b, true));
    assert!(!state.hover(0, a, false));
    assert_eq!(state.preview, Some(b));
    state.cancel();
    assert!(state.preview.is_none());
    assert!(!state.hover(0, a, true));
    assert!(state.hover(state.generation, b, true));
    state.close();
    assert_eq!(state.preview, None);
    assert!(state.hits.is_empty());
}

#[test]
fn search_uses_a_fixed_center_until_refreshed_and_escape_restores_the_map() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = map_window(&app, true)?;
    window.simulate_resize(size(px(515.), px(508.)));
    window.update(|_, cx| panel.update(cx, prepare));
    let trigger = map_button(&mut window, "map-nearby").center();
    window.simulate_click(trigger, Modifiers::default());
    window.run_until_parked();
    let bounds = app.read(|cx| {
        let map = panel.read(cx);
        let search = &map.chrome.nearby;
        assert!(search.open);
        assert!(!map.show_bottom_bar());
        assert_eq!(search.kind, Some(Feature::Village));
        assert_eq!(search.origin, [-13, 300]);
        assert!(!search.choices.contains(&Feature::SlimeChunk));
        assert!(!search.choices.contains(&Feature::Spawn));
        map.camera.bounds
    });
    let refresh = map_button(&mut window, "map-nearby-here");
    assert!(bounds.contains(&refresh.origin) && bounds.contains(&refresh.bottom_right()));
    window.simulate_keystrokes("right");
    app.read(|cx| {
        let map = panel.read(cx);
        assert_ne!(map.camera.center[0], -12.25);
        assert_eq!(map.chrome.nearby.origin, [-13, 300]);
    });
    window.simulate_click(refresh.center(), Modifiers::default());
    app.read(|cx| {
        let map = panel.read(cx);
        assert_eq!(
            map.chrome.nearby.origin,
            map.camera.center.map(|v| v.floor() as i32)
        );
    });
    window.simulate_keystrokes("escape");
    app.read(|cx| {
        let map = panel.read(cx);
        assert!(map.show_bottom_bar());
        assert!(!map.chrome.nearby.open);
    });
    window.simulate_keystrokes("n");
    app.read(|cx| assert!(panel.read(cx).chrome.nearby.open));
    app.quit();
    Ok(())
}

#[test]
fn result_click_keeps_zoom_and_world_draft_and_opens_the_hidden_layer() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = map_window(&app, true)?;
    let target = Marker {
        kind: Feature::TrailRuins,
        at: [608, 32],
        ship: None,
    };
    window.update(|window, cx| {
        panel.update(cx, |map, cx| {
            prepare(map, cx);
            map.seed
                .update(cx, |field, cx| field.set_value("999", window, cx));
            map.open_nearby(Some(target.kind), window, cx);
            assert!(!map.layers.contains(target.kind));
            let state = &mut map.chrome.nearby;
            let mut query = NearbySearch::new(target.kind, state.origin, 1024);
            query.accept(&[target]);
            assert!(state.update(state.generation, &query, None));
            assert_eq!(state.hits, [target]);
            cx.notify();
        });
    });
    let jump = map_button(&mut window, ("map-nearby-result", 0_usize));
    window.simulate_click(jump.center(), Modifiers::default());
    window.run_until_parked();
    app.read(|cx| {
        let map = panel.read(cx);
        assert!(!map.chrome.nearby.open);
        assert!(map.layers.contains(target.kind));
        assert!(map.layers.contains(Feature::Village));
        assert_eq!(map.camera.scale, 64.);
        assert_eq!(map.camera.center, [608., 32.]);
        assert_eq!(map.selected_marker(), Some(target));
        assert_eq!(map.marker_at(map.camera.bounds.center()), Some(target));
        assert_eq!(map.seed.read(cx).value().as_ref(), "999");
        assert_eq!(map.generated_seed.as_ref().unwrap().seed, "10292992");
    });
    window.simulate_keystrokes("alt-left");
    app.read(|cx| assert_eq!(panel.read(cx).camera.center, [-12.25, 300.5]));
    app.quit();
    Ok(())
}

#[test]
fn switching_dimensions_cancels_the_panel_and_filters_the_next_picker() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = map_window(&app, true)?;
    window.update(|window, cx| {
        panel.update(cx, |map, cx| {
            prepare(map, cx);
            map.open_nearby(Some(Feature::Mansion), window, cx);
            assert_eq!(map.chrome.nearby.kind, Some(Feature::Mansion));
            let world = map.configured_world(Dimension::End, cx).unwrap();
            map.dimension = Dimension::End;
            map.activate_world(world, cx);
            assert!(!map.chrome.nearby.open);
            map.open_nearby(None, window, cx);
            let state = &map.chrome.nearby;
            assert_eq!(state.kind, Some(Feature::EndCity));
            assert_eq!(state.choices, [Feature::EndCity, Feature::EndGateway]);
        });
    });
    app.quit();
    Ok(())
}

#[test]
fn changing_the_generator_rejects_late_search_results_after_reopening() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = map_window(&app, true)?;
    window.update(|window, cx| {
        panel.update(cx, |map, cx| {
            prepare(map, cx);
            map.activate_world(
                World::new("12345", "26.4", Dimension::Overworld, 64).unwrap(),
                cx,
            );
            check_world_changes(map, window, cx);
        });
    });
    app.quit();
    Ok(())
}

fn check_world_changes(map: &mut SeedMap, window: &mut Window, cx: &mut Context<'_, SeedMap>) {
    let world = |seed, version| World::new(seed, version, Dimension::Overworld, 64).unwrap();
    for next in [
        world("333", "26.4"),
        world("333", "1.21.3"),
        world("333", "1.21.3").with_large_biomes(true),
    ] {
        map.open_nearby(Some(Feature::Mansion), window, cx);
        let old = map.chrome.nearby.generation;
        let query = NearbySearch::new(Feature::Mansion, [0, 0], 4096);
        assert!(map.chrome.nearby.open);
        assert!(map.chrome.nearby.update(old, &query, None));
        map.activate_world(next, cx);
        let state = &mut map.chrome.nearby;
        assert!(!state.open);
        assert!(state.task.is_none());
        assert!(state.progress.is_none() && state.error.is_none());
        assert_ne!(old, state.generation);
        assert!(!state.update(old, &query, Some(QueryError::Unavailable)));
        map.open_nearby(Some(Feature::Mansion), window, cx);
        let state = &mut map.chrome.nearby;
        assert!(state.open);
        assert!(!state.update(old, &query, Some(QueryError::Unavailable)));
    }
}

#[test]
fn long_coordinates_stay_accessible_when_the_window_or_language_changes() -> gpui::Result<()> {
    use axlauncher_ui::{ElementId, accessibility_snapshots, set_interface_locale};
    let app = TestAppContext::single();
    let (mut window, panel) = map_window(&app, true)?;
    let target = Marker {
        at: [-29_999_999, -29_999_998],
        kind: Feature::Outpost,
        ship: None,
    };
    window.update(|window, cx| {
        panel.update(cx, |map, cx| {
            prepare(map, cx);
            map.open_nearby(Some(target.kind), window, cx);
            let state = &mut map.chrome.nearby;
            state.origin = [-29_990_000; 2];
            state.hits = vec![target];
            state.error = None;
            cx.notify();
        });
    });
    for (width, locale, bearing, unit) in [
        (640., "en-US", "NW", "blocks"),
        (640., "zh-CN", "西北", "格"),
        (1128., "en-US", "NW", "blocks"),
        (1128., "zh-CN", "西北", "格"),
    ] {
        window.simulate_resize(size(px(width), px(890.)));
        window.update(|window, cx| {
            set_interface_locale(locale, cx);
            panel.update(cx, |map, cx| map.refresh_language(window, cx));
        });
        let result = map_button(&mut window, ("map-nearby-result", 0_usize));
        let copy = map_button(&mut window, ("map-nearby-copy", 0_usize));
        assert!(result.right() <= copy.left() && copy.right() <= px(width));
        window.update(|window, _| {
            let id = ElementId::from(("map-nearby-result", 0_usize));
            let nodes = accessibility_snapshots(window);
            let label = nodes
                .iter()
                .find(|node| node.path().last() == Some(&id))
                .and_then(|node| node.label())
                .unwrap();
            assert!(
                label.contains("-29999999") && label.contains("-29999998"),
                "{label}"
            );
            assert!(label.contains(bearing) && label.contains(unit), "{label}");
        });
    }
    app.quit();
    Ok(())
}
