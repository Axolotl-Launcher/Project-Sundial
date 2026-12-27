// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{
    cmp::Reverse,
    collections::{BTreeSet, VecDeque},
    sync::Arc,
};

use super::fusion::{RankedWindow, Take, kway_take, rrf_window};
use super::{ProjectSummary, Provider, SourceWindow};
use crate::desktop::content_catalog::{
    PAGE_SIZE, SearchOrder, SearchRequest, SkipReason, SourceStatus,
    identity::{PairMap, SourceRef},
};

const WINDOW: usize = PAGE_SIZE as usize;

mod seek;

pub(in crate::desktop::content_catalog) struct Pending {
    index: usize,
    provider: Provider,
    cursor: Cursor,
}

impl Pending {
    fn index(&self) -> usize {
        self.index
    }

    pub(in crate::desktop::content_catalog) fn provider(&self) -> Provider {
        self.provider
    }

    pub(in crate::desktop::content_catalog) fn cursor(&self) -> Cursor {
        self.cursor
    }
}

/// A continuation for either a version listing or a discovery search.
#[derive(Clone)]
pub struct PageCursor(CursorState);

#[derive(Clone)]
enum CursorState {
    Provider(Cursor),
    Search(Box<SearchCursor>),
}

impl PageCursor {
    /// Continues a search towards the requested page using the current ranking and filters.
    pub fn for_search_page(&self, number: usize) -> Self {
        let mut next = self.clone();
        if let CursorState::Search(cursor) = &mut next.0 {
            cursor.target = number;
        }
        next
    }

    pub(in crate::desktop::content_catalog) fn new(cursor: Cursor) -> Self {
        Self(CursorState::Provider(cursor))
    }

    pub(in crate::desktop::content_catalog) fn provider_cursor(&self) -> Option<Cursor> {
        match self.0 {
            CursorState::Provider(cursor) => Some(cursor),
            CursorState::Search(_) => None,
        }
    }

    pub(in crate::desktop::content_catalog) fn resume_search(
        self,
        request: &mut SearchRequest,
    ) -> Result<SearchCursor, String> {
        match self.0 {
            CursorState::Search(mut state) => {
                request.category_ids = std::mem::take(&mut state.category_ids);
                Ok(*state)
            }
            CursorState::Provider(_) => Err("The page belongs to a version listing.".into()),
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::desktop::content_catalog) enum Cursor {
    Modrinth(u32),
    CurseForge(crate::desktop::curseforge::PageRequest),
    BbsMc(u32),
}

impl Cursor {
    pub(in crate::desktop::content_catalog) fn rank_offset(self) -> usize {
        match self {
            Self::Modrinth(offset) | Self::BbsMc(offset) => offset as usize,
            Self::CurseForge(page) => page.index() as usize,
        }
    }

    fn first(provider: Provider) -> Result<Self, String> {
        Ok(match provider {
            Provider::Modrinth => Self::Modrinth(0),
            Provider::CurseForge => Self::CurseForge(
                crate::desktop::curseforge::PageRequest::new(0, super::super::PAGE_SIZE)
                    .map_err(|error| error.to_string())?,
            ),
            Provider::BbsMc => Self::BbsMc(0),
        })
    }
}

#[derive(Clone)]
enum SourceState {
    Live { cursor: Cursor, remaining: u64 },
    Exhausted,
    Failed(String),
    Skipped(SkipReason),
}

impl SourceState {
    fn status(&self) -> SourceStatus {
        match self {
            Self::Live { .. } | Self::Exhausted => SourceStatus::Ok,
            Self::Failed(error) => SourceStatus::Failed(error.clone()),
            Self::Skipped(reason) => SourceStatus::Skipped(*reason),
        }
    }

    fn cursor(&self) -> Option<Cursor> {
        match self {
            Self::Live { cursor, .. } => Some(*cursor),
            _ => None,
        }
    }

    fn remaining(&self) -> u64 {
        match self {
            Self::Live { remaining, .. } => *remaining,
            _ => 0,
        }
    }
}

#[derive(Clone)]
struct Source {
    provider: Provider,
    state: SourceState,
}

impl Source {
    fn new(provider: Provider, status: SourceStatus) -> Result<Self, String> {
        let state = match status {
            SourceStatus::Ok => SourceState::Live {
                cursor: Cursor::first(provider)?,
                remaining: 0,
            },
            SourceStatus::Failed(error) => SourceState::Failed(error),
            SourceStatus::Skipped(reason) => SourceState::Skipped(reason),
        };
        Ok(Self { provider, state })
    }
}

#[derive(Clone)]
enum Merge {
    Rrf(VecDeque<ProjectSummary>),
    Ordered(SearchOrder, Vec<VecDeque<ProjectSummary>>),
}

#[derive(Clone)]
pub(in crate::desktop::content_catalog) struct SearchCursor {
    category_ids: tokio::sync::OnceCell<Vec<u32>>,
    sources: Vec<Source>,
    local: Arc<[ProjectSummary]>,
    window: usize,
    merge: Merge,
    seen: Arc<BTreeSet<SourceRef>>,
    pairs: Arc<PairMap>,
    number: usize,
    target: usize,
    skipped: usize,
    /// Raw ranks are usable only while the streams have full, distinct windows.
    can_skip: bool,
}

impl SearchCursor {
    pub(in crate::desktop::content_catalog) fn finish(
        mut self,
        request: SearchRequest,
        items: &mut [ProjectSummary],
    ) -> (Option<PageCursor>, Vec<(Provider, SourceStatus)>, u64) {
        let sources = self
            .sources
            .iter()
            .map(|source| (source.provider, source.state.status()))
            .collect();
        self.number += usize::from(!items.is_empty());
        for item in items {
            item.identify(&self.pairs);
        }
        let remaining = self.remaining();
        let total = (self.position().1 as u64).saturating_add(remaining);
        let next = (remaining > 0).then(|| {
            self.category_ids = request.category_ids;
            PageCursor(CursorState::Search(Box::new(self)))
        });
        (next, sources, total)
    }

    pub(in crate::desktop::content_catalog) fn new(
        statuses: impl Iterator<Item = (Provider, SourceStatus)>,
        order: SearchOrder,
        pairs: Arc<PairMap>,
    ) -> Result<Self, String> {
        let sources: Vec<_> = statuses
            .map(|(provider, status)| Source::new(provider, status))
            .collect::<Result<Vec<_>, _>>()?;
        let merge = match order {
            SearchOrder::Automatic => Merge::Rrf(VecDeque::new()),
            order => Merge::Ordered(order, vec![VecDeque::new(); sources.len() + 1]),
        };
        let active = |provider| {
            sources
                .iter()
                .any(|source| source.provider == provider && source.state.cursor().is_some())
        };
        let overlap =
            !pairs.is_empty() && active(Provider::Modrinth) && active(Provider::CurseForge);
        // CurseForge ranks by rating, then each window is sorted by likes.
        // Only sequential reads can reproduce that order across window boundaries.
        let local_ranking = order == SearchOrder::Follows && active(Provider::CurseForge);
        Ok(Self {
            category_ids: tokio::sync::OnceCell::new(),
            sources,
            local: Arc::default(),
            window: 0,
            merge,
            seen: Arc::default(),
            pairs,
            number: 1,
            target: 1,
            skipped: 0,
            can_skip: !overlap && !local_ranking,
        })
    }

    pub(in crate::desktop::content_catalog) fn ready(&self) -> Vec<Pending> {
        self.sources
            .iter()
            .enumerate()
            .filter_map(|(index, source)| {
                Some(Pending {
                    index,
                    provider: source.provider,
                    cursor: source.state.cursor()?,
                })
            })
            .collect()
    }

    /// Count pending matches exactly once, then add each catalog's unread hits.
    fn remaining(&self) -> u64 {
        let mut pending = BTreeSet::new();
        let count = |item: &ProjectSummary| {
            pending.insert(self.pairs.identity(&item.source_ref()).clone());
        };
        match &self.merge {
            Merge::Rrf(buffer) => buffer
                .iter()
                .chain(self.local.iter().skip(self.window * WINDOW))
                .for_each(count),
            Merge::Ordered(_, queues) => queues.iter().flatten().for_each(count),
        }
        let known = pending.difference(&self.seen).count() as u64;
        self.sources
            .iter()
            .map(|source| source.state.remaining())
            .fold(known, u64::saturating_add)
    }

    fn set_local(&mut self, mut local: Vec<ProjectSummary>) {
        self.can_skip &= local.is_empty();
        if let Merge::Ordered(order, _) = self.merge {
            local.sort_by_cached_key(|project| Reverse(order.rank(project)));
        }
        let mut identities = BTreeSet::new();
        local.retain(|item| identities.insert(self.pairs.identity(&item.source_ref()).clone()));
        self.local = local.into();
        if let Merge::Ordered(_, queues) = &mut self.merge {
            queues[0].extend(self.local.iter().cloned());
        }
    }

    fn admit(&mut self, item: &ProjectSummary) -> bool {
        let id = self.pairs.identity(&item.source_ref()).clone();
        Arc::make_mut(&mut self.seen).insert(id)
    }

    pub(in crate::desktop::content_catalog) fn take(&mut self) -> Take<Pending> {
        loop {
            match self.take_next() {
                Take::Item(item) if !self.admit(&item) => self.can_skip = false,
                remaining => return remaining,
            }
        }
    }

    fn take_next(&mut self) -> Take<Pending> {
        let live = self.ready();
        match &mut self.merge {
            Merge::Rrf(buffer) => match buffer.pop_front() {
                Some(item) => Take::Item(Box::new(item)),
                None if live.is_empty() && self.window * WINDOW >= self.local.len() => Take::Done,
                None => Take::Refill(live),
            },
            Merge::Ordered(order, queues) => kway_take(queues, live, Pending::index, *order),
        }
    }

    fn append(&mut self, batch: Vec<RankedWindow>) {
        match &mut self.merge {
            Merge::Rrf(buffer) => {
                let offset = self.window * WINDOW;
                let items = self
                    .local
                    .iter()
                    .skip(offset)
                    .take(WINDOW)
                    .cloned()
                    .collect();
                let local = RankedWindow {
                    source: 0,
                    offset,
                    items,
                };
                let rows = batch.iter().map(|window| window.items.len()).sum::<usize>();
                let fused = rrf_window(std::iter::once(local).chain(batch), &self.pairs);
                self.can_skip &= fused.len() == rows;
                buffer.extend(fused);
                self.window += 1;
            }
            Merge::Ordered(_, queues) => batch
                .into_iter()
                .for_each(|window| queues[window.source].extend(window.items)),
        }
    }

    pub(in crate::desktop::content_catalog) fn apply(
        &mut self,
        batch: Vec<(Pending, Result<SourceWindow, String>)>,
        local: Option<Vec<ProjectSummary>>,
    ) {
        let ranked = batch
            .into_iter()
            .filter_map(|(pending, result)| self.apply_window(pending, result))
            .collect();
        if let Some(local) = local {
            self.set_local(local);
        }
        self.append(ranked);
    }

    fn apply_window(
        &mut self,
        pending: Pending,
        result: Result<SourceWindow, String>,
    ) -> Option<RankedWindow> {
        let source = &mut self.sources[pending.index];
        let window = match result {
            Ok(success) => success,
            Err(error) => {
                self.can_skip = false;
                source.state = SourceState::Failed(error);
                return None;
            }
        };
        if window.next.is_some() && window.items.len() != WINDOW {
            self.can_skip = false;
        }
        source.state = window
            .next
            .map_or(SourceState::Exhausted, |cursor| SourceState::Live {
                cursor,
                remaining: window.total.saturating_sub(cursor.rank_offset() as u64),
            });
        Some(RankedWindow {
            source: pending.index + 1,
            offset: pending.cursor.rank_offset(),
            items: window.items,
        })
    }
}
