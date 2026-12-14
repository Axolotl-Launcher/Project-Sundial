// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::Cell;

use super::*;

struct RankedCatalogs {
    requests: Cell<usize>,
    sizes: [usize; 2],
}

impl RankedCatalogs {
    fn new(sizes: [usize; 2]) -> Self {
        Self {
            requests: Cell::default(),
            sizes,
        }
    }
}

impl SourceFetch for RankedCatalogs {
    async fn search(
        &self,
        cursor: Cursor,
        _: &str,
        _: &SearchRequest,
    ) -> Result<SourceWindow, String> {
        self.requests.set(self.requests.get() + 1);
        let (provider, index) = match cursor {
            Cursor::Modrinth(_) => (Modrinth, 0),
            Cursor::CurseForge(_) => (CurseForge, 1),
            Cursor::BbsMc(_) => panic!("unexpected source"),
        };
        let start = cursor.rank_offset();
        let size = self.sizes[index];
        assert!(start < size);
        let end = (start + WINDOW).min(size);
        let next = match cursor {
            _ if end == size => None,
            Cursor::CurseForge(_) => Some(Cursor::CurseForge(
                crate::desktop::curseforge::PageRequest::new(end as u32, PAGE_SIZE).unwrap(),
            )),
            _ => Some(Cursor::Modrinth(end as u32)),
        };
        let items = (start..end)
            .map(|rank| {
                let position = rank * 2 + index;
                project(provider, position, 20_000 - position as u64)
            })
            .collect();
        Ok(SourceWindow {
            items,
            next,
            total: size as u64,
        })
    }

    async fn local(
        &self,
        _: Provider,
        _: Vec<String>,
        _: &SearchRequest,
    ) -> Result<Vec<ProjectSummary>, String> {
        panic!("no local name index")
    }
}

async fn jump(
    fetch: &RankedCatalogs,
    term: &str,
    target: usize,
    scope: SearchScope,
) -> Page<ProjectSummary> {
    let query = || SearchRequest {
        scope,
        ..request(term, ProjectKind::Mod)
    };
    let (first, _, _) =
        expect_search(search_page(query(), None, fetch, None, true, Arc::default()).await);
    let cursor = first.next.expect("continuation").for_search_page(target);
    let Lookup::Search {
        page,
        total,
        number,
        offset,
        ..
    } = search_page(query(), Some(cursor), fetch, None, true, Arc::default())
        .await
        .unwrap()
    else {
        panic!("expected a search page")
    };
    assert_eq!(total, fetch.sizes.iter().sum::<usize>() as u64);
    assert_eq!(number, target);
    assert_eq!(offset, (number - 1) * WINDOW);
    assert!(!page.items.is_empty());
    page
}

#[tokio::test]
async fn both_rankings_seek_to_the_tail_without_reading_the_whole_catalog() {
    for term in ["example", ""] {
        let fetch = RankedCatalogs::new([4_001, 4_001]);
        let page = jump(&fetch, term, 501, SearchScope::All).await;
        assert_eq!(ids(&page), ["8000", "8001"]);
        assert!(page.next.is_none());
        assert!(fetch.requests.get() <= 6);
    }
}

#[tokio::test]
async fn a_middle_jump_merges_by_rank_and_can_resume_sequentially() {
    for term in ["example", ""] {
        let fetch = RankedCatalogs::new([4_001, 4_001]);
        let page = jump(&fetch, term, 183, SearchScope::All).await;
        assert_eq!(
            ids(&page),
            (2912..2928).map(|id| id.to_string()).collect::<Vec<_>>()
        );
        let (after, _, _) = expect_search(
            search_page(
                request(term, ProjectKind::Mod),
                page.next,
                &fetch,
                None,
                true,
                Arc::default(),
            )
            .await,
        );
        assert_eq!(
            ids(&after),
            (2928..2944).map(|id| id.to_string()).collect::<Vec<_>>()
        );
        assert!(fetch.requests.get() < 50);
    }
}

#[tokio::test]
async fn a_jump_past_a_short_source_keeps_the_other_sources_rank() {
    for term in ["example", ""] {
        let fetch = RankedCatalogs::new([4_001, 67]);
        let page = jump(&fetch, term, 253, SearchScope::All).await;
        let expected = (3965..3981)
            .map(|id| (id * 2).to_string())
            .collect::<Vec<_>>();
        assert_eq!(ids(&page), expected);
    }
}

#[tokio::test]
async fn a_single_source_can_go_to_the_last_page_in_one_more_request() {
    for term in ["example", ""] {
        let fetch = RankedCatalogs::new([0, 9_999]);
        let page = jump(&fetch, term, 625, SearchScope::Only(CurseForge)).await;
        assert_eq!(page.items.len(), 15);
        assert_eq!(ids(&page).first(), Some(&"19969"));
        assert!(page.next.is_none());
        assert_eq!(fetch.requests.get(), 2);
    }
}
