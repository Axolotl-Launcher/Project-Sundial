// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Immutable snapshots indexed only once, when their file is first opened.

use axlauncher_core::desktop::diagnostics::{LogPreview, RunReport};
use std::sync::Arc;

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

/// Keep a single copy of each snapshot. Even empty lines can be numerous.
pub(super) struct Lines {
    content: Content,
    starts: Vec<usize>,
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
        let text = content.text();
        let starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(index, _)| index + 1))
            .take_while(|&index| index < text.len())
            .collect();
        Self { content, starts }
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
        let line = &self.content.text()[start..end];
        Some(
            line.strip_suffix("\r\n")
                .or_else(|| line.strip_suffix('\n'))
                .unwrap_or(line),
        )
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

    pub(super) fn matches(&self, query: &str) -> Vec<Hit> {
        let mut ascii = String::new();
        self.content
            .text()
            .lines()
            .enumerate()
            .filter_map(|(index, line)| {
                let offset = match_offset(line, query, &mut ascii)?;
                Some(Hit {
                    line: index,
                    offset,
                })
            })
            .collect()
    }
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
