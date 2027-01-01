// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn fixture() -> NameIndex {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../tests/backend/owners/content/content_names/names.sqlite3");
    NameIndex::open(&path).unwrap()
}

#[test]
fn search_orders_exact_abbreviations_names_prefixes_tags_and_substrings() {
    let index = fixture();
    let results = index.search("c-r", Some(Platform::Modrinth));
    assert_eq!(results[0].tier(), Tier::Abbreviation);
    assert_eq!(results[0].names().en(), Some("Create"));
    let results = index.search("机械动力", Some(Platform::Modrinth));
    assert_eq!(
        results.iter().map(|item| item.tier()).collect::<Vec<_>>(),
        [Tier::Name, Tier::ChinesePrefix, Tier::Tag]
    );
    assert_eq!(index.search("addon", None)[0].tier(), Tier::Contains);
    assert_eq!(
        index.segment("CR自动化 机械动力"),
        ["CR", "自动化", "机械动力"]
    );
}

#[test]
fn paired_projects_share_names_and_keep_their_provider_ids() {
    let index = fixture();
    let modern = ProjectRef::new(Platform::Modrinth, "Create");
    let forge = ProjectRef::new(Platform::CurseForge, 100);
    assert_eq!(index.names(&modern), index.names(&forge));
    assert_eq!(index.pairs().collect::<Vec<_>>(), [(&modern, &forge)]);
}

#[test]
fn english_words_stay_whole_even_when_they_start_with_a_known_alias() {
    let index = fixture();
    assert_eq!(index.segment("Structures"), ["Structures"]);
    assert_eq!(index.rewrite("Structures"), "Structures");
    assert_eq!(index.rewrite("St. John's Map"), "St. John's Map");
    assert_eq!(
        index.rewrite("CR自动化 Structures"),
        "Create 自动化 Structures"
    );
}

#[test]
fn mixed_terms_and_rewrites_use_the_same_index() {
    let index = fixture();
    let hits = index.search("机械动力 附属", Some(Platform::Modrinth));
    assert_eq!(hits.first().unwrap().project().id(), "Addon");
    assert_eq!(index.rewrite("机械动力"), "Create");
    assert_eq!(index.rewrite("cr"), "Create");
    assert_eq!(index.rewrite("CR自动化"), "Create 自动化");
    assert_eq!(index.rewrite("CR 自动化"), "Create 自动化");
    assert_eq!(index.rewrite("ＣＲ 自动化"), "Create 自动化");
}

#[test]
fn the_verified_bundled_index_is_reused_until_idle() {
    use std::time::{Duration, Instant};

    let now = Instant::now();
    let idle = Duration::from_secs(30);
    let first = embedded().unwrap();
    let cached = Arc::downgrade(&first);
    assert!(!database::expire(now).unwrap());
    assert!(!database::expire(now + idle).unwrap());
    assert!(first.pairs().next().is_some());
    drop(first);
    assert!(!database::expire(now + idle).unwrap());
    let repeated = embedded().unwrap();
    assert!(Arc::ptr_eq(&repeated, &cached.upgrade().unwrap()));
    drop(repeated);
    assert!(!database::expire(now + idle * 2).unwrap());
    assert!(!database::expire(now + idle * 3 - Duration::from_secs(1)).unwrap());
    assert!(database::expire(now + idle * 3).unwrap());
    assert!(cached.upgrade().is_none());
}

#[test]
fn the_bundled_database_loads_names_and_pairs_from_its_verified_image() {
    let index = database::load_embedded().unwrap();
    assert!(index.pairs().next().is_some());
    assert!(!index.search("Create", None).is_empty());
}
