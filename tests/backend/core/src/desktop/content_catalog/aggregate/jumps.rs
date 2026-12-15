// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::Cell;

use super::*;

struct RankedCatalogs {
    requests: Cell<usize>,
    sizes: [usize; 2],
    batch: usize,
    fail_from: Option<(Provider, usize)>,
}

impl RankedCatalogs {
    fn new(sizes: [usize; 2]) -> Self {
        Self {
            requests: Cell::default(),
            sizes,
            batch: WINDOW,
            fail_from: None,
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
        if self
            .fail_from
            .is_some_and(|(source, offset)| provider == source && start >= offset)
        {
            return Err("offline".into());
        }
        let size = self.sizes[index];
        assert!(start < size);
        let end = (start + self.batch).min(size);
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

fn paired_ranks(count: usize, shift: usize) -> Arc<PairMap> {
    use crate::desktop::content_catalog::identity::SourceRef;
    let pairs: Vec<_> = (0..count)
        .map(|rank| {
            let modern = SourceRef(Modrinth, (rank * 2).to_string());
            let forge = SourceRef(CurseForge, ((rank + shift) * 2 + 1).to_string());
            (modern.project_ref().unwrap(), forge.project_ref().unwrap())
        })
        .collect();
    Arc::new(PairMap::from_pairs(&pairs))
}

struct Results {
    page: Page<ProjectSummary>,
    number: usize,
    offset: usize,
    total: u64,
    sources: Vec<(Provider, SourceStatus)>,
}

async fn results(
    fetch: &RankedCatalogs,
    term: &str,
    cursor: Option<PageCursor>,
    pairs: Arc<PairMap>,
) -> Results {
    let mut query = request(term, ProjectKind::Mod);
    if fetch.sizes[1] == 0 {
        query.scope = SearchScope::Only(Modrinth);
    }
    let lookup = search_page(query, cursor, fetch, None, true, pairs)
        .await
        .unwrap();
    search_results(lookup)
}

fn search_results(lookup: Lookup) -> Results {
    let Lookup::Search {
        page,
        number,
        offset,
        total,
        sources,
    } = lookup
    else {
        panic!("expected search results")
    };
    Results {
        page,
        number,
        offset,
        total,
        sources,
    }
}

async fn compare_jump(fetch: &RankedCatalogs, term: &str, pairs: Arc<PairMap>, target: usize) {
    let first = results(fetch, term, None, pairs).await;
    let mut next = first.page.next.unwrap();
    let jump = next.for_search_page(target);
    for _ in 2..target {
        next = results(fetch, term, Some(next), Arc::default())
            .await
            .page
            .next
            .unwrap();
    }
    let mut sequential = Some(next);
    let mut jumped = Some(jump);
    for number in target..=target + 1 {
        let expected = results(fetch, term, sequential, Arc::default()).await;
        let actual = results(fetch, term, jumped, Arc::default()).await;
        assert_eq!(actual.number, number);
        assert_eq!(actual.offset, expected.offset);
        assert_eq!(ids(&actual.page), ids(&expected.page));
        assert_eq!(actual.total, expected.total);
        sequential = expected.page.next;
        jumped = actual.page.next;
    }
}

#[tokio::test]
async fn jumps_count_each_counterpart_once_even_across_windows() {
    for term in ["example", ""] {
        let fetch = RankedCatalogs::new([96, 96]);
        compare_jump(&fetch, term, paired_ranks(96, 0), 4).await;
        compare_jump(&fetch, term, paired_ranks(64, 22), 5).await;
    }
}

#[tokio::test]
async fn short_nonterminal_batches_use_the_same_page_boundaries_when_jumping() {
    let mut fetch = RankedCatalogs::new([100, 0]);
    fetch.batch = 3;
    for term in ["example", ""] {
        compare_jump(&fetch, term, Arc::default(), 5).await;
    }
}

#[tokio::test]
async fn a_failed_download_probe_keeps_buffered_rows_and_the_healthy_source() {
    let mut fetch = RankedCatalogs::new([160, 160]);
    fetch.fail_from = Some((CurseForge, WINDOW));
    let first = results(&fetch, "", None, Arc::default()).await;
    let jump = first.page.next.unwrap().for_search_page(8);
    let result = results(&fetch, "", Some(jump), Arc::default()).await;
    assert_eq!((result.number, result.offset, result.total), (8, 112, 176));
    assert_eq!(ids(&result.page).first(), Some(&"192"));
    assert_eq!(
        result.sources,
        [
            (Modrinth, SourceStatus::Ok),
            (CurseForge, SourceStatus::Failed("offline".into())),
        ]
    );
}

#[tokio::test]
async fn a_late_probe_failure_rolls_back_the_speculative_prefix() {
    let mut fetch = RankedCatalogs::new([160, 160]);
    // The first probe succeeds and consumes a Modrinth prefix. Its next probe fails.
    fetch.fail_from = Some((Modrinth, 64));
    let first = results(&fetch, "", None, Arc::default()).await;
    let jump = first.page.next.unwrap().for_search_page(8);
    let result = results(&fetch, "", Some(jump), Arc::default()).await;
    assert_eq!((result.number, result.offset, result.total), (8, 112, 176));
    assert_eq!(ids(&result.page).first(), Some(&"193"));
    assert_eq!(
        result.sources[0],
        (Modrinth, SourceStatus::Failed("offline".into()))
    );
}

#[tokio::test]
async fn a_bounded_jump_resumes_on_the_next_real_page_with_its_original_target() {
    let mut fetch = RankedCatalogs::new([240, 0]);
    fetch.batch = 3;
    let rows = fetch.batch * MAX_WINDOWS_PER_PAGE;
    let target = MAX_PAGES_PER_LOOKUP + 3;
    for term in ["example", ""] {
        let first = results(&fetch, term, None, Arc::default()).await;
        let jump = first.page.next.unwrap().for_search_page(target);
        let partial = results(&fetch, term, Some(jump), Arc::default()).await;
        assert!(partial.number < target);
        assert_eq!(partial.offset, (partial.number - 1) * rows);
        let answer = results(&fetch, term, partial.page.next, Arc::default()).await;
        assert_eq!(
            (answer.number, answer.offset),
            (target, (target - 1) * rows)
        );
        assert_eq!(answer.page.items[0].id, (answer.offset * 2).to_string());
    }
}

#[tokio::test]
async fn a_jump_past_an_overestimated_total_returns_the_last_unique_page() {
    let fetch = RankedCatalogs::new([64, 64]);
    for term in ["example", ""] {
        let first = results(&fetch, term, None, paired_ranks(64, 0)).await;
        let jump = first.page.next.unwrap().for_search_page(7);
        let answer = results(&fetch, term, Some(jump), Arc::default()).await;
        assert_eq!((answer.number, answer.offset, answer.total), (4, 48, 64));
        assert_eq!(answer.page.items.len(), WINDOW);
        assert!(answer.page.next.is_none());
    }
}

#[tokio::test]
async fn duplicate_only_refills_keep_the_current_page_and_resume_the_pending_jump() {
    for term in ["example", ""] {
        check_duplicate_refills(term).await;
    }
}

async fn check_duplicate_refills(term: &str) {
    let fetch = Catalogs::default();
    let query = || request(term, ProjectKind::Mod);
    // The first two windows admit one project. The next two admit none.
    for offset in [0, 16, 32, 48] {
        fetch.window_with_total(
            Modrinth,
            offset,
            vec![project(Modrinth, "same", 5); WINDOW],
            Some(Cursor::Modrinth((offset + WINDOW) as u32)),
            96,
        );
    }
    for offset in [64, 80] {
        let items = (offset..offset + WINDOW)
            .map(|id| project(Modrinth, id, 1))
            .collect();
        let next = (offset == 64).then_some(Cursor::Modrinth(80));
        fetch.window(Modrinth, offset, items, next);
    }
    let read = async |cursor| {
        search_results(
            search_page(query(), cursor, &fetch, None, false, Arc::default())
                .await
                .unwrap(),
        )
    };
    let jump = read(None).await.page.next.unwrap().for_search_page(3);
    let partial = read(Some(jump)).await;
    assert_eq!((partial.number, partial.offset), (2, 1));
    assert!(partial.page.items.is_empty());
    assert_eq!(fetch.queries.borrow().len(), 4);
    let answer = read(partial.page.next).await;
    assert_eq!((answer.number, answer.offset, answer.total), (3, 17, 33));
    assert_eq!(ids(&answer.page).first(), Some(&"80"));
    assert!(answer.page.next.is_none());
}
