// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[tokio::test]
async fn explicit_order_survives_empty_search_and_merges_only_checked_sources() {
    for (order, first) in [
        (SearchOrder::Follows, "forge"),
        (SearchOrder::Updated, "modern"),
        (SearchOrder::Newest, "forge"),
    ] {
        let fetch = Catalogs::default();
        let mut modern = project(Modrinth, "modern", 300);
        modern.updated = Some("2026-02-01T05:00:00Z".into());
        modern.published = Some("2025-02-01T00:00:00Z".into());
        let mut forge = project(CurseForge, "forge", 100);
        forge.follows = Some(80);
        forge.updated = Some("2026-02-01T09:00:00+08:00".into());
        forge.published = Some("2026-01-01T00:00:00Z".into());
        fetch.window(Modrinth, 0, vec![modern], None);
        fetch.window(CurseForge, 0, vec![forge], None);
        let query = SearchRequest {
            scope: SearchScope::Primary,
            order,
            ..request("", ProjectKind::Modpack)
        };
        let (page, sources, total) =
            expect_search(search_page(query, None, &fetch, None, true, Arc::default()).await);
        assert_eq!(total, 2);
        assert_eq!(sources.len(), 2);
        assert_eq!(ids(&page)[0], first);
        assert!(fetch.queries.borrow().iter().all(|query| query.3 == order));
    }
}

fn add_rating_window(fetch: &Catalogs, offset: usize) {
    let end = offset + WINDOW;
    let next = (offset < WINDOW * 2).then(|| {
        Cursor::CurseForge(
            crate::desktop::curseforge::PageRequest::new(end as u32, PAGE_SIZE).unwrap(),
        )
    });
    let rows = (offset..end)
        .map(|index| {
            let mut row = project(CurseForge, index, 0);
            row.follows = Some((end - index + offset) as u64);
            row
        })
        .collect();
    fetch.window(CurseForge, offset, rows, next);
}

#[tokio::test]
async fn following_a_cursor_reuses_category_ids_and_preserves_window_order() {
    let fetch = Catalogs::default();
    for offset in [0, WINDOW, WINDOW * 2] {
        add_rating_window(&fetch, offset);
    }
    let query = || SearchRequest {
        scope: SearchScope::Only(CurseForge),
        order: SearchOrder::Follows,
        ..request("test", ProjectKind::Mod)
    };
    let initial = query();
    initial.category_ids.set(vec![42]).unwrap();
    let (first, _, _) =
        expect_search(search_page(initial, None, &fetch, None, true, Arc::default()).await);
    let next = first.next.unwrap().for_search_page(3);
    let mut resumed = query();
    next.clone().resume_search(&mut resumed).unwrap();
    assert_eq!(resumed.category_ids.get(), Some(&vec![42]));
    let (last, _, _) =
        expect_search(search_page(query(), Some(next), &fetch, None, true, Arc::default()).await);
    assert_eq!(ids(&last)[0], (2 * WINDOW).to_string());
    let offsets: Vec<_> = fetch.queries.borrow().iter().map(|query| query.1).collect();
    assert_eq!(offsets, [0, WINDOW, 2 * WINDOW]);
}

#[tokio::test]
async fn empty_search_refills_only_the_source_with_an_empty_download_queue() {
    let fetch = Catalogs::default();
    fetch.window(
        Modrinth,
        0,
        vec![project(Modrinth, "largest", 100)],
        Some(Cursor::Modrinth(16)),
    );
    fetch.window(CurseForge, 0, vec![project(CurseForge, "2", 80)], None);
    fetch.window(
        Modrinth,
        16,
        vec![
            project(Modrinth, "middle", 90),
            project(Modrinth, "last", 10),
        ],
        None,
    );
    let Lookup::Search { page, .. } = search_page(
        request("", ProjectKind::Mod),
        None,
        &fetch,
        None,
        true,
        Arc::default(),
    )
    .await
    .unwrap() else {
        panic!("expected search results");
    };
    assert_eq!(ids(&page), ["largest", "middle", "2", "last"]);
    assert!(page.next.is_none());
    assert_eq!(
        *fetch.queries.borrow(),
        [
            (Modrinth, 0, "".into(), SearchOrder::Downloads),
            (CurseForge, 0, "".into(), SearchOrder::Downloads),
            (Modrinth, 16, "".into(), SearchOrder::Downloads)
        ]
    );
}
