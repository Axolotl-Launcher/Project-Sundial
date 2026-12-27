// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Discover retains visited pages and the continuation at the end of each loaded range.

use std::collections::BTreeMap;

use axlauncher_core::desktop::content_catalog::{
    PAGE_SIZE, PageCursor, ProjectSummary, Provider, SourceStatus,
};
use axlauncher_ui::{Context, Window};

use super::{Discover, Output, ProjectTab, Query};

pub(super) struct SearchBatch {
    pub(super) items: Vec<ProjectSummary>,
    pub(super) sources: Vec<(Provider, SourceStatus)>,
    pub(super) total: u64,
    pub(super) offset: usize,
}

impl SearchBatch {
    fn failures(&self) -> impl Iterator<Item = (Provider, &str)> {
        self.sources
            .iter()
            .filter_map(|(provider, status)| match status {
                SourceStatus::Failed(reason) => Some((*provider, reason.as_str())),
                _ => None,
            })
    }
}

/// Keyed by page so a jump to a distant result does not allocate the intervening pages.
pub(super) struct Pages<T> {
    selected: usize,
    loaded: BTreeMap<usize, T>,
    cursors: BTreeMap<usize, PageCursor>,
}

impl<T> Pages<T> {
    pub(super) fn new(current: T, next: Option<PageCursor>) -> Self {
        Self {
            selected: 1,
            loaded: BTreeMap::from([(1, current)]),
            cursors: next.into_iter().map(|cursor| (2, cursor)).collect(),
        }
    }

    pub(super) fn number(&self) -> usize {
        self.selected
    }

    fn last(&self) -> usize {
        self.loaded
            .last_key_value()
            .map_or(1, |(&number, _)| number)
    }

    pub(super) fn reachable(&self) -> usize {
        let last = self.last();
        last + usize::from(self.cursors.contains_key(&(last + 1)))
    }

    pub(super) fn append(&mut self, page: T, next: Option<PageCursor>) {
        self.selected = self.last() + 1;
        self.insert(self.selected, page, next);
    }

    fn insert(&mut self, number: usize, page: T, next: Option<PageCursor>) {
        self.loaded.insert(number, page);
        self.cursors.remove(&number);
        if let Some(next) = next
            && !self.loaded.contains_key(&(number + 1))
        {
            self.cursors.insert(number + 1, next);
        }
    }

    pub(super) fn skip_empty(&mut self, next: Option<PageCursor>) -> PageTurn {
        let number = self.last() + 1;
        if let Some(next) = next {
            self.cursors.insert(number, next);
            PageTurn::Continue(number)
        } else {
            self.cursors.remove(&number);
            PageTurn::Idle
        }
    }

    fn visit(&mut self, number: usize) -> bool {
        if number == self.selected || !self.loaded.contains_key(&number) {
            return false;
        }
        self.selected = number;
        true
    }
}

impl<T> Pages<Vec<T>> {
    fn cursor_for(&self, number: usize) -> Option<PageCursor> {
        self.cursors.get(&number).cloned()
    }

    pub(super) fn numbered_items(&self) -> (usize, &[T]) {
        (
            self.selected,
            self.loaded.get(&self.selected).map_or(&[], Vec::as_slice),
        )
    }
}

impl Pages<SearchBatch> {
    pub(super) fn projects(&self) -> &[ProjectSummary] {
        self.loaded
            .get(&self.selected)
            .map_or(&[], |page| &page.items)
    }

    /// Going back changes the visible rows, but the newest batch knows the most
    /// about duplicates and source failures for the whole search.
    fn latest(&self) -> Option<&SearchBatch> {
        self.loaded.last_key_value().map(|(_, batch)| batch)
    }

    pub(super) fn sources(&self) -> &[(Provider, SourceStatus)] {
        self.latest().map_or(&[], |page| &page.sources)
    }

    pub(super) fn total_pages(&self) -> usize {
        let Some(page) = self.latest() else { return 1 };
        let end = page.offset + page.items.len();
        let remaining = page.total.saturating_sub(end as u64);
        let more = remaining.div_ceil(u64::from(PAGE_SIZE));
        let predicted = self
            .last()
            .saturating_add(usize::try_from(more).unwrap_or(usize::MAX));
        predicted.max(self.reachable())
    }

    fn cursor_for(&self, number: usize) -> Option<PageCursor> {
        let (_, cursor) = self.cursors.range(..=number).next_back()?;
        Some(cursor.for_search_page(number))
    }

    /// Zero-based result indices. Deduplication can leave any page partly full.
    pub(super) fn result_count(&self) -> (std::ops::Range<usize>, u64) {
        let start = self
            .loaded
            .get(&self.selected)
            .map_or(0, |page| page.offset);
        (
            start..start + self.projects().len(),
            self.latest().map_or(0, |page| page.total),
        )
    }

    pub(super) fn receive(
        &mut self,
        number: usize,
        target: usize,
        batch: SearchBatch,
        next: Option<PageCursor>,
    ) -> PageTurn {
        if batch.items.is_empty() {
            return self.skip_search_batch(batch, next, number, target);
        }
        // An exact merge can take several bounded lookups. Retain its checkpoint
        // without replacing the displayed page while the jump is in progress.
        if number < target
            && let Some(cursor) = next
        {
            self.cursors.insert(number + 1, cursor);
            return PageTurn::Loading(target);
        }
        if number < self.last() && (next.is_none() || self.shifted(number, &batch)) {
            self.discard_after(number);
        }
        self.insert(number, batch, next);
        self.selected = number;
        PageTurn::Idle
    }

    fn shifted(&self, number: usize, batch: &SearchBatch) -> bool {
        let Some((&later, cached)) = self.loaded.range(number + 1..).next() else {
            return false;
        };
        let gap = (later - number - 1).saturating_mul(usize::from(PAGE_SIZE));
        cached.offset != (batch.offset + batch.items.len()).saturating_add(gap)
            || batch.total != cached.total
            || self.overlaps_later(number, batch)
    }

    fn overlaps_later(&self, number: usize, batch: &SearchBatch) -> bool {
        let ids: std::collections::BTreeSet<_> = batch
            .items
            .iter()
            .map(|project| (project.source, project.id.as_str()))
            .collect();
        self.loaded
            .range(number + 1..)
            .flat_map(|(_, page)| &page.items)
            .any(|project| {
                ids.contains(&(project.source, project.id.as_str()))
                    || project
                        .counterpart
                        .as_ref()
                        .is_some_and(|(source, id)| ids.contains(&(*source, id.as_str())))
            })
    }

    fn discard_after(&mut self, number: usize) {
        self.loaded.retain(|&key, _| key <= number);
        self.cursors.retain(|&key, _| key <= number);
        if self.selected > number {
            self.selected = self.last();
        }
    }

    fn skip_search_batch(
        &mut self,
        batch: SearchBatch,
        next: Option<PageCursor>,
        number: usize,
        target: usize,
    ) -> PageTurn {
        if next.is_none()
            && let Some(reason) = self.new_failure(&batch)
        {
            return PageTurn::Failed(target, reason);
        }
        if let Some(next) = next {
            self.cursors.insert(number, next);
            return PageTurn::Continue(target);
        }
        self.discard_after(number.saturating_sub(1));
        if let Some(mut latest) = self.loaded.last_entry() {
            latest.get_mut().total = batch.total;
            latest.get_mut().sources = batch.sources;
        }
        let corrected = self.total_pages().min(number.saturating_sub(1));
        if corrected > self.last() && self.cursors.contains_key(&(self.last() + 1)) {
            return PageTurn::Loading(corrected);
        }
        self.selected = self.last();
        PageTurn::Idle
    }

    /// Failures carried over from earlier batches cannot be retried by the
    /// current cursor. Only a newly failed provider warrants a page retry.
    fn new_failure(&self, batch: &SearchBatch) -> Option<String> {
        let frontier = self.latest()?;
        batch
            .failures()
            .find(|(provider, _)| {
                !frontier
                    .failures()
                    .any(|(previous, _)| previous == *provider)
            })
            .map(|(_, reason)| reason.to_owned())
    }
}

#[derive(Default)]
pub(super) enum PageTurn {
    #[default]
    Idle,
    Loading(usize),
    Continue(usize),
    Failed(usize, String),
}

impl PageTurn {
    pub(super) fn loading(&self) -> Option<usize> {
        match self {
            Self::Loading(number) => Some(*number),
            _ => None,
        }
    }
}

impl Discover {
    pub(super) fn turning_page(&self) -> bool {
        self.page_turn.loading().is_some() && self.page_numbers().is_some()
    }

    pub(super) fn page_numbers(&self) -> Option<(usize, usize)> {
        match &self.output {
            Some(Output::Search { pages, .. }) => Some((pages.number(), pages.total_pages())),
            Some(Output::Project(project))
                if self.tab == ProjectTab::Versions && !self.loading_project() =>
            {
                let pages = project.versions.as_ref().ok()?;
                Some((pages.number(), pages.reachable()))
            }
            _ => None,
        }
    }

    pub(super) fn go_to_page(
        &mut self,
        number: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some((current, total)) = self.page_numbers() else {
            return;
        };
        if self.request.is_some() || current == number || !(1..=total).contains(&number) {
            return;
        }
        let cached = match &mut self.output {
            Some(Output::Search { pages, .. }) => pages.visit(number),
            Some(Output::Project(project)) => project
                .versions
                .as_mut()
                .is_ok_and(|pages| pages.visit(number)),
            _ => return,
        };
        if !cached {
            self.request_page(number, window, cx);
            return;
        }
        self.page_turn = PageTurn::Idle;
        self.error = None;
        if let Some(Output::Search { images, .. }) = &mut self.output {
            *images = self.renderer.images(cx);
            self.search_page_changed(cx);
        } else {
            self.presentation.versions_anchor.scroll_to(window, cx);
            cx.notify();
        }
    }

    pub(super) fn retry_listing(&mut self, window: &Window, cx: &mut Context<'_, Self>) {
        self.request_page(1, window, cx);
    }

    pub(super) fn request_page(
        &mut self,
        number: usize,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.request.is_some() {
            return;
        }
        let query = match &self.output {
            Some(Output::Search {
                term,
                kind,
                order,
                pages,
                ..
            }) => Query::Search {
                scope: self.scope,
                filters: self.catalog_filters(cx),
                target: None,
                term: term.clone(),
                kind: *kind,
                order: *order,
                cursor: pages.cursor_for(number),
            },
            Some(Output::Project(project)) => Query::Versions {
                provider: project.project.source,
                project_id: project.project.id.clone(),
                cursor: project
                    .versions
                    .as_ref()
                    .ok()
                    .and_then(|pages| pages.cursor_for(number)),
            },
            _ => return,
        };
        if number > 1
            && matches!(
                query,
                Query::Search { cursor: None, .. } | Query::Versions { cursor: None, .. }
            )
        {
            self.page_turn = PageTurn::Idle;
            return;
        }
        self.start(query, window, cx);
        if number > 1 {
            self.page_turn = PageTurn::Loading(number);
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/frontend/app/src/discover/pagination.rs"]
mod tests;
