// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::tests::{chamber_window, draw, trial};
use super::*;
use axlauncher_ui::{ElementId, accessibility_snapshots, px, set_interface_locale, size};
use gpui::{TestAppContext, VisualTestContext};
use serde_json::json;

fn fixture() -> Layout {
    let mut layout = trial();
    layout.insight = serde_json::from_value(json!({
        "pieces": [
            {"id":0,"name":"a","floor":1,"role":"secret","position":[0,0,0],"rotation":0},
            {"id":1,"name":"b","floor":2,"role":"stairs","position":[0,8,0],"rotation":90}
        ],
        "containers": [
            {"id":0,"piece":1,"type":"suspicious_gravel","x":0,"z":0,"table":"archaeology/trail_ruins_rare"},
            {"id":1,"piece":1,"type":"suspicious_gravel","x":1,"z":0,"table":"archaeology/trail_ruins_rare"}
        ],
        "markers": [
            {"piece":0,"type":"unseeded_chest","x":0,"y":1,"z":0},
            {"piece":1,"type":"sponge_room","amount":36,"x":0,"y":8,"z":0}
        ]
    })).unwrap();
    layout
}

#[test]
fn filters_keep_native_indices_and_intersect_categories_with_floors() {
    let layout = fixture();
    let order = |floor, group| RoomFilter { floor, group }.order(&layout);
    assert_eq!(order(None, Group::Rooms), [0, 1]);
    assert_eq!(order(None, Group::Loot), [0, 1]);
    assert_eq!(order(None, Group::Secrets), [0]);
    assert_eq!(order(None, Group::Rare), [1]);
    assert_eq!(order(None, Group::Marker(LandmarkKind::SpongeRoom)), [1]);
    assert_eq!(order(Some(2), Group::Rooms), [1]);
    assert!(order(Some(2), Group::Secrets).is_empty());
}

#[test]
fn outpost_connectors_never_shift_the_following_tower() {
    let mut layout = trial();
    layout.parts[0].name = "pillager_outpost/feature_plate".into();
    layout.parts[1].name = "pillager_outpost/watchtower".into();
    assert_eq!(RoomFilter::default().order(&layout), [1]);
}

fn select(window: &mut VisualTestContext, group: &'static str, index: usize) {
    let target = ElementId::NamedChild(std::sync::Arc::new(group.into()), index.to_string().into());
    let at = window.update(|w, _| {
        accessibility_snapshots(w)
            .iter()
            .find(|node| node.path().last() == Some(&target))
            .unwrap_or_else(|| panic!("Missing {target:?}"))
            .bounds()
            .center()
    });
    window.simulate_click(at, gpui::Modifiers::default());
    draw(window);
}

#[test]
fn filtering_keeps_the_preview_still_and_a_map_click_reveals_excluded_rooms() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = chamber_window(&app, fixture(), None)?;
    window.simulate_resize(size(px(420.), px(1050.)));
    window.update(|_, cx| {
        set_interface_locale("zh-CN", cx);
        panel.update(cx, |panel, cx| {
            panel.marker.kind = Feature::Mansion;
            panel.orbit.zoom = 1.7;
            panel.orbit.pan = [1., 2., 3.];
            panel.redraw(cx);
        });
    });
    draw(&mut window);
    let camera = || {
        app.read(|cx| {
            let panel = panel.read(cx);
            (panel.preview.get(), panel.orbit)
        })
    };
    let before = camera();
    select(&mut window, "piece-groups", 2);
    app.read(|cx| assert_eq!(panel.read(cx).part_order, [0]));
    select(&mut window, "piece-floors", 2);
    app.read(|cx| assert!(panel.read(cx).part_order.is_empty()));
    assert!(before == camera());
    window.update(|window, cx| {
        panel.update(cx, |panel, cx| panel.focus_quietly(Some(1), window, cx));
    });
    draw(&mut window);
    app.read(|cx| {
        let panel = panel.read(cx);
        assert_eq!(panel.part_order, [0, 1]);
        assert_eq!(panel.orbit.focus, Some(1));
        assert!(panel.part_scroll.bounds_for_item(2).is_some());
    });
    app.quit();
    Ok(())
}

#[test]
fn room_names_keep_the_variant_number_and_hide_internal_paths() {
    use super::super::labels::{piece, table};
    let app = TestAppContext::single();
    for (locale, hall, secret, rare) in [
        ("en-US", "Tower hall 3", "Obsidian room · 1×1", "Rare finds"),
        ("zh-CN", "塔楼大厅 3", "黑曜石密室 · 1×1", "稀有考古战利品"),
        ("zh-TW", "塔樓大廳 3", "黑曜石密室 · 1×1", "稀有考古戰利品"),
    ] {
        app.update(|cx| {
            set_interface_locale(locale, cx);
            assert_eq!(
                piece(Feature::TrailRuins, "trail_ruins/tower/hall_3", None, cx),
                hall
            );
            assert_eq!(
                piece(Feature::Mansion, "woodland_mansion/1x1_as3", None, cx),
                secret
            );
            assert_eq!(table("archaeology/trail_ruins_rare", cx), rare);
        });
    }
    app.quit();
}
