// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::{
    Feature, Marker, Pick,
    tests::{map_button, map_window},
};
use super::*;
use gpui::TestAppContext;

const MANSION: Marker = Marker {
    kind: Feature::Mansion,
    at: [-17, 23],
    ship: None,
};

#[test]
fn overworld_and_nether_positions_convert_at_one_to_eight() {
    let to_nether = linked_position([-17., 23.], Dimension::Overworld, Dimension::Nether);
    assert_eq!(to_nether, Some([-3., 2.]));
    let back = linked_position([-3., 2.], Dimension::Nether, Dimension::Overworld);
    assert_eq!(back, Some([-24., 16.]));
    assert_eq!(
        linked_position([1., 1.], Dimension::Overworld, Dimension::End),
        None
    );
}

#[test]
fn escape_unwinds_the_open_surface_before_the_pin_and_expanded_view() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = map_window(&app, true)?;
    window.update(|window, cx| {
        panel.update(cx, |map, cx| {
            map.select_marker(MANSION, window, cx);
            map.part_focus = Some(3);
            cx.notify();
        })
    });
    for id in ["map-fullscreen", "map-settings"] {
        let at = map_button(&mut window, id).center();
        window.simulate_click(at, gpui::Modifiers::default());
    }
    app.read(|cx| assert!(panel.read(cx).chrome.settings_open));
    window.simulate_keystrokes("escape");
    app.read(|cx| {
        let map = panel.read(cx);
        assert!(!map.chrome.settings_open);
        assert_eq!(map.selected_marker(), Some(MANSION));
        assert!(map.chrome.expanded);
    });
    window.simulate_keystrokes("escape");
    app.read(|cx| {
        let map = panel.read(cx);
        assert!(map.pin.is_none() && map.selected_marker().is_none());
        assert!(map.focused_part().is_none());
        assert!(map.chrome.expanded);
    });
    window.simulate_keystrokes("escape");
    app.read(|cx| assert!(!panel.read(cx).chrome.expanded));
    app.quit();
    Ok(())
}

#[test]
fn linked_coordinates_keep_the_pin_but_forget_the_structure_and_old_world() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = map_window(&app, true)?;
    let world = World::new("1", "26.4", Dimension::Overworld, 128).unwrap();
    let nether = World::new("1", "26.4", Dimension::Nether, 128).unwrap();
    let other = World::new("2", "26.4", Dimension::Nether, 128).unwrap();
    window.update(|window, cx| {
        panel.update(cx, |map, cx| {
            map.world = Some(world);
            map.layers.set(Feature::Mansion, true);
            map.select_marker(MANSION, window, cx);
            map.part_focus = Some(7);
            map.ruler.push([0, 1]);
            map.reconcile_selection(world.with_terrain(false, false));
            assert_eq!(map.selected_marker(), Some(MANSION));
            assert_eq!(map.focused_part(), Some(7));
            map.link_dimension(world.dimension(), nether.dimension());
            map.reconcile_selection(nether);
            assert_eq!(map.pin, Some([-3, 2]));
            assert_eq!(map.pick, Pick::Point);
            assert!(map.focused_part().is_none());
            assert!(map.ruler.is_empty());
            map.world = Some(nether);
            map.reconcile_selection(other);
            assert!(map.pin.is_none() && map.linked.is_none());
        })
    });
    app.quit();
    Ok(())
}
