// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::desktop::content_catalog::identity::SourceRef;

fn linked_projects() -> Arc<PairMap> {
    let pair = (
        SourceRef(Modrinth, "modern".into()).project_ref().unwrap(),
        SourceRef(CurseForge, "42".into()).project_ref().unwrap(),
    );
    Arc::new(PairMap::from_pairs(&[pair]))
}

#[tokio::test]
async fn both_sorts_count_unread_and_buffered_hits_without_fetching_extra_pages() {
    for term in ["example", ""] {
        let fetch = Catalogs::default();
        let forge = crate::desktop::curseforge::PageRequest::new(16, PAGE_SIZE).unwrap();
        let mut modern = vec![project(Modrinth, "modern", 99)];
        modern.extend((1..16).map(|id| project(Modrinth, id, 1)));
        fetch.window_with_total(Modrinth, 0, modern, Some(Cursor::Modrinth(16)), 250);
        let mut forge_items = vec![project(CurseForge, "42", 99)];
        forge_items.extend((1..16).map(|id| project(CurseForge, id, 1)));
        fetch.window_with_total(
            CurseForge,
            0,
            forge_items,
            Some(Cursor::CurseForge(forge)),
            120,
        );
        fetch.window(BbsMc, 0, vec![project(BbsMc, "42", 9)], None);
        let (page, _, total) = expect_search(
            search_page(
                request(term, ProjectKind::Modpack),
                None,
                &fetch,
                None,
                true,
                linked_projects(),
            )
            .await,
        );
        assert_eq!(page.items.len(), WINDOW);
        assert!(page.next.is_some());
        // Only the confirmed Modrinth/CurseForge pair overlaps. Equal IDs alone don't.
        assert_eq!(total, 370);
        assert_eq!(fetch.queries.borrow().len(), 3);
    }
}

#[tokio::test]
async fn fully_fetched_sources_give_an_exact_total_before_the_last_visible_page() {
    assert_buffered_total("example").await;
    assert_buffered_total("").await;
}

async fn assert_buffered_total(term: &str) {
    let fetch = Catalogs::default();
    let mut modern = vec![project(Modrinth, "modern", 200)];
    modern.extend((1..16).map(|id| project(Modrinth, id, 100)));
    fetch.window(Modrinth, 0, modern, None);
    fetch.window(
        CurseForge,
        0,
        vec![project(CurseForge, "42", 1), project(CurseForge, 50, 1)],
        None,
    );
    let mut cursor = None;
    for expected_size in [16, 1] {
        let (page, _, total) = expect_search(
            search_page(
                request(term, ProjectKind::Mod),
                cursor,
                &fetch,
                None,
                true,
                linked_projects(),
            )
            .await,
        );
        assert_eq!(total, 17);
        assert_eq!(page.items.len(), expected_size);
        cursor = page.next;
    }
    assert!(cursor.is_none());
    assert_eq!(fetch.queries.borrow().len(), 2);
}

#[tokio::test]
async fn duplicate_only_tail_does_not_create_a_phantom_page() {
    let fetch = Catalogs::default();
    let mut modern = vec![project(Modrinth, "modern", 200)];
    modern.extend((1..16).map(|id| project(Modrinth, id, 100)));
    fetch.window(Modrinth, 0, modern, None);
    fetch.window(CurseForge, 0, vec![project(CurseForge, "42", 1)], None);
    let (page, _, total) = expect_search(
        search_page(
            request("", ProjectKind::Mod),
            None,
            &fetch,
            None,
            true,
            linked_projects(),
        )
        .await,
    );
    assert_eq!(total, 16);
    assert!(page.next.is_none());
}

#[tokio::test]
async fn a_single_catalog_reports_its_accessible_count_and_discards_it_if_it_fails() {
    let fetch = Catalogs::default();
    let modern = (0..16).map(|id| project(Modrinth, id, 1)).collect();
    fetch.window_with_total(Modrinth, 0, modern, Some(Cursor::Modrinth(16)), 83);
    fetch
        .windows
        .borrow_mut()
        .insert((Modrinth, 16), Err("offline".into()));
    let mut cursor = None;
    for expected in [83, 16] {
        let (page, _, total) = expect_search(
            search_page(
                request("example", ProjectKind::Mod),
                cursor,
                &fetch,
                None,
                false,
                Arc::default(),
            )
            .await,
        );
        assert_eq!(total, expected);
        cursor = page.next;
    }
    assert!(cursor.is_none());
}
