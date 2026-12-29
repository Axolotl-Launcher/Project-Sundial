// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Immutable snapshots indexed only once, when their file is first opened.

use axlauncher_core::desktop::diagnostics::{LogPreview, RunReport};
use std::{ops::Range, sync::Arc};

type Read = Box<dyn FnOnce() -> Lines + Send>;

enum Load {
    // Taking the reader starts a single background read. A second selection
    // while it is running just waits for the same result.
    Pending(Option<Read>),
    Ready(Arc<Lines>),
}

pub(super) struct File {
    name: String,
    evidence: Option<usize>,
    load: Load,
}

impl File {
    pub(super) fn name(&self) -> &str {
        &self.name
    }

    pub(super) fn evidence(&self) -> Option<usize> {
        self.evidence
    }

    pub(super) fn lines(&self) -> Option<&Arc<Lines>> {
        match &self.load {
            Load::Pending(_) => None,
            Load::Ready(lines) => Some(lines),
        }
    }

    pub(super) fn cache(&mut self, lines: Arc<Lines>) {
        self.load = Load::Ready(lines);
    }

    pub(super) fn snapshots(report: &Arc<RunReport>) -> Vec<Self> {
        report
            .log_names()
            .map(|name| Self::snapshot(report, name))
            .collect()
    }

    fn snapshot(report: &Arc<RunReport>, name: &str) -> Self {
        let evidence = report
            .primary_location()
            .filter(|target| target.name == name)
            .map(|target| target.line);
        let report = report.clone();
        let file = name.to_owned();
        Self::deferred(name.to_owned(), evidence, move || {
            report.log_preview(&file).map_or_else(
                || Lines::new(String::new()),
                |log| Lines::index(Content::Captured(Arc::new(log))),
            )
        })
    }

    pub(super) fn inline(name: String, text: String, line: Option<usize>) -> Self {
        Self::deferred(name, line, move || Lines::new(text))
    }

    pub(super) fn deferred(
        name: String,
        line: Option<usize>,
        read: impl FnOnce() -> Lines + Send + 'static,
    ) -> Self {
        Self {
            name,
            evidence: line.and_then(|line| line.checked_sub(1)),
            load: Load::Pending(Some(Box::new(read))),
        }
    }

    pub(super) fn take_reader(&mut self) -> Option<Read> {
        match &mut self.load {
            Load::Pending(read) => read.take(),
            Load::Ready(_) => None,
        }
    }
}

enum Content {
    Captured(Arc<LogPreview>),
    Inline(String),
}

impl Content {
    fn text(&self) -> &str {
        match self {
            Self::Captured(log) => log.text(),
            Self::Inline(text) => text,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Hit {
    pub(super) line: usize,
    pub(super) offset: usize,
}

impl Hit {
    pub(super) fn start(line: usize) -> Self {
        Self { line, offset: 0 }
    }
}

pub(super) struct Matches {
    pub(super) hits: Vec<Hit>,
    pub(super) widest: usize,
}

// Bound shaping work even if a log contains a whole document on one line.
fn preview_range(line: &str, offset: usize) -> Range<usize> {
    // Preserve normal timestamp and stream prefixes for matches near the start.
    let start = if offset <= 32 {
        0
    } else {
        line.floor_char_boundary(offset - 16)
    };
    let end = line.floor_char_boundary((start + 512).min(line.len()));
    start..end
}

pub(super) fn excerpt(line: &str, offset: usize) -> String {
    let Range { start, end } = preview_range(line, offset);
    let mut text = String::with_capacity(end - start + 6);
    if start > 0 {
        text.push('…');
    }
    text.push_str(&line[start..end]);
    if end < line.len() {
        text.push('…');
    }
    text
}

// UniformList measures one representative row with the active font. Estimate
// its index during the existing scan so scrolling never rescans the log.
#[derive(Clone, Copy, Default)]
struct RowWidth {
    row: usize,
    columns: usize,
}

impl RowWidth {
    fn measure(row: usize, line: &str, offset: usize) -> Self {
        let range = preview_range(line, offset);
        let clipped = usize::from(range.start > 0) + usize::from(range.end < line.len());
        Self {
            row,
            columns: estimated_columns(&line[range]) + clipped,
        }
    }
}

#[derive(Default)]
struct Widest {
    first: RowWidth,
    second: RowWidth,
}

impl Widest {
    fn consider(&mut self, candidate: RowWidth) {
        if candidate.columns > self.first.columns {
            self.second = self.first;
            self.first = candidate;
        } else if candidate.columns > self.second.columns {
            self.second = candidate;
        }
    }
}

fn estimated_columns(preview: &str) -> usize {
    if preview.is_ascii() {
        return preview.len();
    }
    // Approximate wide glyphs in CJK text, keeping the common ASCII path cheap.
    preview
        .chars()
        .map(|ch| if ch.len_utf8() >= 3 { 2 } else { 1 })
        .sum()
}

/// Keep a single copy of each snapshot. Even empty lines can be numerous.
pub(super) struct Lines {
    content: Content,
    starts: Vec<usize>,
    widest: Widest,
}

impl Lines {
    pub(super) fn new(text: String) -> Self {
        Self::index(Content::Inline(text))
    }

    pub(super) fn snapshot(&self) -> Option<Arc<LogPreview>> {
        match &self.content {
            Content::Captured(log) => Some(log.clone()),
            Content::Inline(_) => None,
        }
    }

    fn index(content: Content) -> Self {
        let mut starts = Vec::new();
        let mut widest = Widest::default();
        let mut start = 0;
        for raw in content.text().split_inclusive('\n') {
            widest.consider(RowWidth::measure(starts.len(), without_newline(raw), 0));
            starts.push(start);
            start += raw.len();
        }
        Self {
            content,
            starts,
            widest,
        }
    }

    // A jump to a late match can shorten the widest row. The remaining rows
    // must still be able to scroll to their ends.
    pub(super) fn width_row(&self, anchor: Option<Hit>) -> usize {
        let widest = self.widest.first;
        let Some(hit) = anchor.filter(|hit| hit.offset > 0) else {
            return widest.row;
        };
        let Some(line) = self.get(hit.line) else {
            return widest.row;
        };
        let other = if hit.line == widest.row {
            self.widest.second
        } else {
            widest
        };
        let selected = RowWidth::measure(hit.line, line, hit.offset);
        if selected.columns > other.columns {
            hit.line
        } else {
            other.row
        }
    }

    pub(super) fn len(&self) -> usize {
        self.starts.len()
    }

    pub(super) fn get(&self, index: usize) -> Option<&str> {
        let start = *self.starts.get(index)?;
        let end = self
            .starts
            .get(index + 1)
            .copied()
            .unwrap_or(self.content.text().len());
        Some(without_newline(&self.content.text()[start..end]))
    }

    pub(super) fn small_enough_for_live_filter(&self) -> bool {
        self.content.text().len() <= 16 * 1024
    }

    pub(super) fn debounce_filter(&self) -> bool {
        self.content.text().len() >= 512 * 1024
    }

    pub(super) fn unfiltered(&self) -> String {
        let mut text = self.content.text().replace("\r\n", "\n");
        if text.ends_with('\n') {
            text.truncate(text.len() - 1);
        }
        text
    }

    pub(super) fn matches(&self, query: &str) -> Matches {
        let mut ascii = String::new();
        let mut widest = RowWidth::default();
        let hits = self
            .content
            .text()
            .lines()
            .enumerate()
            .filter_map(|(line, text)| {
                let offset = match_offset(text, query, &mut ascii)?;
                Some((text, Hit { line, offset }))
            })
            .enumerate()
            .map(|(row, (text, hit))| {
                let width = RowWidth::measure(row, text, hit.offset);
                widest = std::cmp::max_by_key(widest, width, |candidate| candidate.columns);
                hit
            })
            .collect();
        Matches {
            hits,
            widest: widest.row,
        }
    }
}

fn without_newline(line: &str) -> &str {
    line.strip_suffix("\r\n")
        .or_else(|| line.strip_suffix('\n'))
        .unwrap_or(line)
}

fn match_offset(line: &str, query: &str, ascii: &mut String) -> Option<usize> {
    if line.is_ascii() {
        ascii.clear();
        ascii.push_str(line);
        ascii.make_ascii_lowercase();
        return ascii.find(query);
    }
    let offset = line.to_lowercase().find(query)?;
    Some(original_offset(line, offset))
}

// A scalar's lowercase form can use a different number of bytes, as in İ.
fn original_offset(line: &str, target: usize) -> usize {
    let mut folded = 0;
    for (i, ch) in line.char_indices() {
        folded += ch.to_lowercase().map(char::len_utf8).sum::<usize>();
        if folded > target {
            return i;
        }
    }
    line.len()
}

#[cfg(test)]
#[path = "../../../../../../../tests/frontend/app/src/panel/instances/crash_dialog/logs/source.rs"]
mod tests;
