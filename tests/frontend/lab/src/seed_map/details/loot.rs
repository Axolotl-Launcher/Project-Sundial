// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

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
        .items
        .iter()
        .map(|(item, source)| (item.id.as_str(), *source))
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
        restore_order(vec![(3, None)], vec![Err("stopped".into())]),
        Err("stopped".into())
    );
}
