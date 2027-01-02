// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::seed_map::{
    details::{
        projection::{Pins, Target},
        tests::{chamber_window, draw, source_window, trial},
    },
    tests::map_button,
};
use axlauncher_core::desktop::seed_map::Layout;
use axlauncher_storage::DataDir;
use axlauncher_ui::{ElementId, set_interface_locale};
use gpui::{Modifiers, TestAppContext, px, size};
use serde_json::json;

fn sample(id: &str) -> Loot {
    Loot {
        supported: true,
        items: vec![LootItem {
            id: id.to_owned(),
            count: 1,
            enchantments: Vec::new(),
            effect: None,
            duration: None,
        }],
        ..Loot::default()
    }
}

#[test]
fn cached_and_new_inventories_retain_their_order_and_sources() {
    let old = sample("coal");
    let fresh = sample("iron_ingot");
    let cached = vec![
        (41, None),
        (19, Some(old.clone())),
        (12, None),
        (47, Some(old)),
    ];
    let restored = restore_order(cached, vec![Ok(fresh.clone()), Ok(fresh)]).unwrap();
    let shown = combine(&restored);
    let rows = shown
        .loot
        .items
        .iter()
        .zip(shown.sources)
        .map(|(item, source)| (item.id.as_str(), Some(source)))
        .collect::<Vec<_>>();
    assert_eq!(
        rows,
        [
            ("iron_ingot", Some(41)),
            ("coal", Some(19)),
            ("iron_ingot", Some(12)),
            ("coal", Some(47))
        ]
    );
}

#[test]
fn fully_cached_results_need_no_worker_and_missing_results_can_be_retried() {
    let cached = sample("diamond");
    let restored = restore_order(vec![(2, Some(cached.clone()))], vec![]).unwrap();
    assert_eq!(restored, [(2, cached)]);
    assert!(restore_order(vec![(3, None)], vec![]).is_err());
    assert_eq!(
        restore_order(vec![(3, None)], vec![Err(QueryError::Unavailable)]),
        Err(QueryError::Unavailable)
    );
}

fn archaeology() -> Layout {
    let mut layout = trial();
    layout.insight = serde_json::from_value(json!({
        "pieces": [],
        "containers": [
            {"id":34,"piece":0,"type":"suspicious_gravel","x":3,"y":1,"z":2,"table":"archaeology/trail_ruins_common"},
            {"id":17,"piece":1,"type":"suspicious_gravel","x":2,"y":4,"z":1,"table":"archaeology/trail_ruins_rare"}
        ]
    })).unwrap();
    layout
}

#[test]
fn area_results_select_the_original_container_before_the_first_frame() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = source_window(&app, archaeology(), None, Some(17))?;
    window.simulate_resize(size(px(470.), px(840.)));
    draw(&mut window);
    app.read(|cx| {
        let view = panel.read(cx);
        assert_eq!(view.tab, Tab::Layout);
        assert_eq!(view.orbit.tracked, Some(17));
        assert_eq!(view.chosen_container(cx).unwrap().id, 17);
        let hit = view.frame.as_ref().unwrap().hits.last().unwrap();
        assert_eq!(hit.target, Target::Container(17));
        assert!(hit.selected);
    });
    app.quit();
    Ok(())
}

#[test]
fn sources_without_a_piece_model_open_the_matched_inventory() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let mut layout = archaeology();
    layout.parts.clear();
    layout.blocks.clear();
    let (mut window, panel) = source_window(&app, layout, None, Some(34))?;
    draw(&mut window);
    app.read(|cx| {
        let view = panel.read(cx);
        assert_eq!(view.tab, Tab::Loot);
        assert_eq!(view.chosen_container(cx).unwrap().id, 34);
        assert_eq!(view.orbit.tracked, None);
    });
    app.quit();
    Ok(())
}

#[test]
fn searching_copied_rows_uses_their_original_inventory_ids() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = chamber_window(&app, archaeology(), None)?;
    window.simulate_resize(size(px(365.), px(800.)));
    draw(&mut window);
    window.update(|window, cx| {
        panel.update(cx, |view, cx| {
            view.loot
                .remember(&[(34, sample("coal")), (17, sample("minecraft:diamond"))]);
            view.set_tab(Tab::Loot, cx);
        });
        let field = panel.read(cx).loot.filter.field.clone().unwrap();
        field.update(cx, |input, cx| {
            input.focus(window, cx);
            input.replace_all("  DIAMOND ", window, cx);
        });
    });
    draw(&mut window);
    app.read(|cx| assert_eq!(panel.read(cx).loot.filter.rows, [1]));
    let copy = map_button(&mut window, "structure-copy-loot");
    window.simulate_click(copy.center(), Modifiers::default());
    draw(&mut window);
    let text = window.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap());
    let loot: Loot = serde_json::from_str(&text)?;
    assert_eq!(loot, sample("minecraft:diamond"));
    let target = map_button(&mut window, ("structure-locate-loot", 1_usize));
    window.simulate_click(target.center(), Modifiers::default());
    draw(&mut window);
    app.read(|cx| {
        let view = panel.read(cx);
        assert_eq!(view.tab, Tab::Layout);
        assert_eq!(view.orbit.tracked, Some(17));
        assert_eq!(view.orbit.pins, Pins::Containers);
        let frame = view.frame.as_ref().unwrap();
        let pin = frame.hits.last().unwrap();
        assert_eq!(pin.target, Target::Container(17));
        assert_eq!(pin.center, [320.5, 240.5]);
    });
    window.update(|_, cx| panel.update(cx, |view, cx| view.set_tab(Tab::Loot, cx)));
    draw(&mut window);
    app.read(|cx| assert_eq!(panel.read(cx).loot.filter.rows, [1]));
    app.quit();
    Ok(())
}

#[test]
fn opening_loot_before_the_layout_arrives_then_filtering_rare_gravel() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (mut window, panel) = chamber_window(&app, trial(), None)?;
    window.simulate_resize(size(px(320.), px(800.)));
    window.update(|_, cx| {
        panel.update(cx, |view, cx| {
            view.layout = None;
            view.loot = LootPanel::default();
            view.loot
                .remember(&[(34, sample("coal")), (17, sample("music_disc_relic"))]);
            view.set_tab(Tab::Loot, cx);
            assert!(!view.loot.loaded());
            view.loaded(Ok(archaeology()), cx);
            assert_eq!(view.loot.filter.rows, [0, 1]);
        });
    });
    draw(&mut window);
    let group = ElementId::NamedChild(Arc::new("structure-loot-rarity".into()), "1".into());
    let rare = map_button(&mut window, group);
    window.simulate_click(rare.center(), Modifiers::default());
    draw(&mut window);
    app.read(|cx| assert_eq!(panel.read(cx).loot.filter.rows, [1]));
    window.update(|window, cx| {
        panel.update(cx, |view, cx| {
            view.locate_loot(17, window, cx);
            assert_eq!(view.orbit.pins, Pins::Rare);
            view.open_container(34, window, cx);
            assert_eq!(view.loot.filter.rows, [0]);
            assert_eq!(view.loot.shown.as_ref().unwrap().loot, sample("coal"));
        });
    });
    app.quit();
    Ok(())
}

#[test]
fn names_effects_and_enchantments_can_be_found_with_localized_text() {
    use axlauncher_core::desktop::seed_map::structure::loot::Enchantment;
    let app = TestAppContext::single();
    let directory = tempfile::tempdir().unwrap();
    let root: axlauncher_core::desktop::data::DataRoot =
        DataDir::isolated(directory.path()).unwrap().into();
    let items = Items::load(&root).unwrap();
    let mut book = sample("minecraft:enchanted_book").items.remove(0);
    book.enchantments.push(Enchantment {
        id: "minecraft:sharpness".into(),
        level: 3,
    });
    let mut stew = sample("suspicious_stew").items.remove(0);
    stew.effect = Some("minecraft:night_vision".into());
    stew.duration = Some(120);
    app.update(|cx| {
        set_interface_locale("zh-CN", cx);
        for term in ["附魔书", "锋利", "sharpness", "minecraft:enchanted_book"] {
            assert!(matches_item(&book, term, &items, cx), "{term}");
            assert!(!matches_item(&stew, term, &items, cx), "{term}");
        }
        for term in ["夜视", "night_vision", "minecraft:suspicious_stew"] {
            assert!(matches_item(&stew, term, &items, cx), "{term}");
        }
        let trim = sample("wayfinder_armor_trim_smithing_template");
        let disc = sample("music_disc_relic");
        assert!(matches_item(&trim.items[0], "向导", &items, cx));
        assert!(matches_item(&disc.items[0], "aaron cherof", &items, cx));
        set_interface_locale("en-US", cx);
        assert!(matches_item(
            &trim.items[0],
            "wayfinder armor trim",
            &items,
            cx
        ));
    });
    app.quit();
}
