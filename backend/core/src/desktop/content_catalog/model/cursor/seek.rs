// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Jump over ranked prefixes without downloading all intervening projects.

use std::cmp::Reverse;

use futures::future::try_join_all;

use super::{Cursor, Merge, Pending, SearchCursor, SourceState, SourceWindow, WINDOW};
use crate::desktop::content_catalog::PAGE_SIZE;

fn whole_windows(available: usize, rows: impl Fn(usize) -> usize) -> usize {
    let mut low = 0;
    let mut high = available / WINDOW;
    while low < high {
        let mid = low + (high - low).div_ceil(2);
        if rows(mid * WINDOW) <= available {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    low
}

impl Cursor {
    fn advanced(self, count: usize, remaining: u64) -> Result<Self, String> {
        let offset = self
            .rank_offset()
            .checked_add(count)
            .and_then(|offset| u32::try_from(offset).ok())
            .ok_or_else(|| "Catalog offset exceeds the source limit.".to_owned())?;
        match self {
            Self::Modrinth(_) => Ok(Self::Modrinth(offset)),
            Self::BbsMc(_) => Ok(Self::BbsMc(offset)),
            Self::CurseForge(_) => {
                let size = remaining.min(u64::from(PAGE_SIZE)) as u8;
                crate::desktop::curseforge::PageRequest::new(offset, size)
                    .map(Self::CurseForge)
                    .map_err(|error| error.to_string())
            }
        }
    }
}

impl SourceState {
    fn advance(&mut self, count: usize) -> Result<(), String> {
        let Self::Live { cursor, remaining } = self else {
            return Ok(());
        };
        *remaining = remaining.saturating_sub(count as u64);
        if *remaining == 0 {
            *self = Self::Exhausted;
        } else {
            *cursor = cursor.advanced(count, *remaining)?;
        }
        Ok(())
    }
}

impl SearchCursor {
    pub(in crate::desktop::content_catalog) fn position(&self) -> (usize, usize) {
        (self.number, self.skipped + self.seen.len())
    }

    /// Skip a completed, distinct prefix. The caller finishes any partial page
    /// through the same merge and refill limits as an ordinary Next request.
    pub(in crate::desktop::content_catalog) async fn seek(
        &mut self,
        fetch: impl AsyncFn(Pending) -> Result<SourceWindow, String>,
    ) -> Result<usize, String> {
        if self.target <= self.number || !self.can_skip {
            return Ok(0);
        }
        let available = usize::try_from(self.remaining()).unwrap_or(usize::MAX);
        let pages = (self.target - self.number).min(available.saturating_sub(1) / WINDOW);
        let wanted = pages * WINDOW;
        let start = self.position().1;
        if matches!(self.merge, Merge::Rrf(_)) {
            self.skip_ranked_windows(wanted)?;
        } else {
            self.seek_downloads(wanted, fetch).await;
        }
        let advanced = self.position().1 - start;
        self.number += advanced / WINDOW;
        Ok(advanced % WINDOW)
    }

    async fn seek_downloads(
        &mut self,
        wanted: usize,
        fetch: impl AsyncFn(Pending) -> Result<SourceWindow, String>,
    ) {
        let mut trial = self.clone();
        match trial.skip_downloads(wanted, fetch).await {
            Ok(()) => *self = trial,
            Err((index, error)) => {
                // Discard speculative ranks, retaining even the failed source's buffered rows.
                self.sources[index].state = SourceState::Failed(error);
                self.can_skip = false;
            }
        }
    }

    /// Only nonempty pages count. Keep the last reachable page if deduplication
    /// or a failed source has moved the end before the requested page.
    pub(in crate::desktop::content_catalog) fn skip_page(&mut self) -> bool {
        if self.number >= self.target || self.remaining() == 0 {
            return false;
        }
        self.number += 1;
        true
    }

    /// Relevance fuses one whole ranking window from each live source at a time.
    fn skip_ranked_windows(&mut self, wanted: usize) -> Result<(), String> {
        let Merge::Rrf(buffer) = &mut self.merge else {
            return Ok(());
        };
        let mut left = wanted;
        let seen = std::sync::Arc::make_mut(&mut self.seen);
        while left > 0
            && let Some(item) = buffer.pop_front()
        {
            let id = self.pairs.identity(&item.source_ref()).clone();
            left -= usize::from(seen.insert(id));
        }
        let windows = whole_windows(left, |count| self.ranked_prefix(count));
        let count = windows * WINDOW;
        self.window += windows;
        for source in &mut self.sources {
            let skip = count.min(source.state.remaining() as usize);
            self.skipped += skip;
            source.state.advance(skip)?;
        }
        Ok(())
    }

    fn ranked_prefix(&self, count: usize) -> usize {
        self.sources
            .iter()
            .map(|source| count.min(source.state.remaining() as usize))
            .fold(0, usize::saturating_add)
    }

    fn lengths(&self) -> Vec<usize> {
        let Merge::Downloads(queues) = &self.merge else {
            return Vec::new();
        };
        let remaining = self
            .sources
            .iter()
            .map(|source| source.state.remaining() as usize);
        queues
            .iter()
            .skip(1)
            .zip(remaining)
            .map(|(queue, unread)| queue.len().saturating_add(unread))
            .collect()
    }

    async fn skip_downloads(
        &mut self,
        wanted: usize,
        fetch: impl AsyncFn(Pending) -> Result<SourceWindow, String>,
    ) -> Result<(), (usize, String)> {
        let start = self.position().1;
        // Each stream can contribute at most the entire suffix. This makes a
        // jump to the end proportional to the number of sources, not pages.
        let lengths = self.lengths();
        let total = lengths.iter().copied().fold(0usize, usize::saturating_add);
        let suffix = total.saturating_sub(wanted).max(1);
        for (index, length) in lengths.into_iter().enumerate() {
            self.drop_prefix(index, length.saturating_sub(suffix))
                .map_err(|error| (index, error))?;
        }
        // Each round removes a fraction of the remaining distance or exhausts a source.
        let mut left = wanted - (self.position().1 - start);
        while let Some((index, count)) = self.prefix_by_rank(left, &fetch).await? {
            self.drop_prefix(index, count)
                .map_err(|error| (index, error))?;
            left = wanted - (self.position().1 - start);
        }
        Ok(())
    }

    async fn prefix_by_rank(
        &self,
        left: usize,
        fetch: &impl AsyncFn(Pending) -> Result<SourceWindow, String>,
    ) -> Result<Option<(usize, usize)>, (usize, String)> {
        let lengths = self.lengths();
        let streams = lengths.iter().filter(|&&len| len > 0).count();
        let stride = left / streams.max(1);
        if stride < WINDOW || streams == 0 {
            return Ok(None);
        }
        if streams == 1 {
            return Ok(lengths
                .iter()
                .position(|&len| len > 0)
                .map(|index| (index, left.min(lengths[index]))));
        }
        let probes = lengths
            .into_iter()
            .enumerate()
            .filter(|(_, len)| *len > 0)
            .map(|(index, len)| async move {
                self.probe(index, stride.min(len), fetch)
                    .await
                    .map_err(|error| (index, error))
            });
        let candidates = try_join_all(probes).await?;
        // The highest of the k-th elements has at most k-1 predecessors
        // per stream. Its entire prefix precedes the requested rank.
        Ok(candidates
            .into_iter()
            .max()
            .map(|(_, Reverse(index), count)| (index, count)))
    }

    async fn probe(
        &self,
        index: usize,
        count: usize,
        fetch: &impl AsyncFn(Pending) -> Result<SourceWindow, String>,
    ) -> Result<(u64, Reverse<usize>, usize), String> {
        let Merge::Downloads(queues) = &self.merge else {
            return Err("Invalid ranking".into());
        };
        let queue = &queues[index + 1];
        let rank = count - 1;
        if let Some(row) = queue.get(rank) {
            return Ok((row.downloads.unwrap_or_default(), Reverse(index), count));
        }
        let source = &self.sources[index];
        let skip = rank - queue.len();
        let remaining = source.state.remaining().saturating_sub(skip as u64);
        let cursor = source.state.cursor().ok_or("Catalog source exhausted.")?;
        let page = fetch(Pending {
            index,
            provider: source.provider,
            cursor: cursor.advanced(skip, remaining)?,
        })
        .await?;
        let row = page
            .items
            .first()
            .ok_or("The catalog changed during the page jump.")?;
        Ok((row.downloads.unwrap_or_default(), Reverse(index), count))
    }

    fn drop_prefix(&mut self, index: usize, count: usize) -> Result<(), String> {
        let Merge::Downloads(queues) = &mut self.merge else {
            return Ok(());
        };
        let queue = &mut queues[index + 1];
        let known = count.min(queue.len());
        let seen = std::sync::Arc::make_mut(&mut self.seen);
        for row in queue.drain(..known) {
            seen.insert(self.pairs.identity(&row.source_ref()).clone());
        }
        let unread = count - known;
        if unread > 0 {
            self.sources[index].state.advance(unread)?;
            self.skipped += unread;
        }
        Ok(())
    }
}
