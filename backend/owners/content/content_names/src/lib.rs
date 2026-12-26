// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Bilingual names and curated project identities over the processed names database.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use axlauncher_domain::content::{Platform, ProjectRef};
use unicode_normalization::{IsNormalized, UnicodeNormalization, is_nfkc_quick};

mod database;
pub use database::{NameIndexError, embedded};

const MAX_AMBIGUOUS: usize = 20;
const MAX_SEGMENT_BYTES: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    Abbreviation,
    Name,
    ChinesePrefix,
    Tag,
    Contains,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Names<'a> {
    zh: Option<&'a str>,
    en: Option<&'a str>,
}

impl<'a> Names<'a> {
    pub fn zh(self) -> Option<&'a str> {
        self.zh
    }
    pub fn en(self) -> Option<&'a str> {
        self.en
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit<'a> {
    project: &'a ProjectRef,
    names: Names<'a>,
    tier: Tier,
}

impl<'a> Hit<'a> {
    pub fn project(self) -> &'a ProjectRef {
        self.project
    }
    pub fn names(self) -> Names<'a> {
        self.names
    }
    pub fn tier(self) -> Tier {
        self.tier
    }
}

struct Row {
    zh_name: Option<Box<str>>,
    en_name: Option<Box<str>>,
    zh: Arc<str>,
    en: Arc<str>,
    aliases: Box<[Arc<str>]>,
    tags: Box<[Arc<str>]>,
}

impl Row {
    fn names(&self) -> Names<'_> {
        Names {
            zh: self.zh_name.as_deref(),
            en: self.en_name.as_deref(),
        }
    }
}

#[derive(Default)]
pub struct NameIndex {
    rows: BTreeMap<ProjectRef, Vec<Arc<Row>>>,
    pairs: Vec<(ProjectRef, ProjectRef)>,
    terms: BTreeSet<Arc<str>>,
}

impl NameIndex {
    fn add_row(&mut self, project: ProjectRef, row: Arc<Row>) {
        self.rows
            .entry(project)
            .or_insert_with(|| Vec::with_capacity(1))
            .push(row);
    }

    fn add_pair(&mut self, modern: ProjectRef, forge: ProjectRef) -> Result<(), NameIndexError> {
        if modern.platform() != Some(Platform::Modrinth)
            || forge.platform() != Some(Platform::CurseForge)
            || !self.rows.contains_key(&modern)
            || !self.rows.contains_key(&forge)
        {
            return Err(NameIndexError::InvalidData);
        }
        self.pairs.push((modern, forge));
        Ok(())
    }

    /// Bilingual names for a provider project.
    pub fn names(&self, project: &ProjectRef) -> Option<Names<'_>> {
        Some(self.rows.get(project)?.first()?.names())
    }

    /// Each Modrinth and CurseForge pair from the names database appears once.
    pub fn pairs(&self) -> impl Iterator<Item = (&ProjectRef, &ProjectRef)> {
        self.pairs.iter().map(|(modern, forge)| (modern, forge))
    }

    /// Best matching project per reference, with a bounded ambiguous abbreviation tier.
    pub fn search(&self, query: &str, provider: Option<Platform>) -> Vec<Hit<'_>> {
        let segments = self
            .segment(query)
            .into_iter()
            .map(normalize)
            .filter(|segment| !segment.is_empty())
            .collect::<Vec<_>>();
        let query = normalize(query);
        if query.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<_> = self
            .rows
            .iter()
            .filter(|(project, _)| {
                provider.is_none_or(|provider| project.platform() == Some(provider))
            })
            .filter_map(|(project, rows)| best_match(&query, &segments, project, rows))
            .collect();
        hits.sort_by_key(|hit| (hit.tier, hit.project));
        let mut abbreviations = 0;
        hits.retain(|hit| {
            let abbreviation = hit.tier == Tier::Abbreviation;
            abbreviations += usize::from(abbreviation);
            !abbreviation || abbreviations <= MAX_AMBIGUOUS
        });
        hits
    }

    /// Rewrites unambiguous recognized names and abbreviations for provider text search.
    pub fn rewrite(&self, query: &str) -> String {
        let query = query.trim();
        // Ordinary title words such as "and" can also be project abbreviations.
        if !query.contains(is_han)
            && (query.contains(char::is_whitespace) || !self.is_known_segment(query))
        {
            return query.to_owned();
        }
        self.segment(query)
            .into_iter()
            .map(|segment| {
                let names = self
                    .search(segment, None)
                    .into_iter()
                    .filter(|hit| matches!(hit.tier(), Tier::Abbreviation | Tier::Name))
                    .filter_map(|hit| hit.names().en())
                    .collect::<BTreeSet<_>>();
                names
                    .first()
                    .copied()
                    .filter(|_| names.len() == 1)
                    .unwrap_or(segment)
            })
            .fold(String::new(), append_query_segment)
    }

    /// Keeps words intact while matching names and aliases adjacent to Chinese text.
    pub fn segment<'query>(&self, query: &'query str) -> Vec<&'query str> {
        if query.len() > MAX_SEGMENT_BYTES {
            return query.split_whitespace().collect();
        }
        query
            .split_whitespace()
            .flat_map(|word| self.segment_word(word))
            .collect()
    }

    fn segment_word<'query>(&self, mut word: &'query str) -> Vec<&'query str> {
        let mut segments = Vec::new();
        while !word.is_empty() {
            let length = self.longest_segment(word).unwrap_or(word.len());
            let (segment, remaining) = word.split_at(length);
            segments.push(segment);
            word = remaining;
        }
        segments
    }

    fn longest_segment(&self, word: &str) -> Option<usize> {
        word.char_indices()
            .filter(|&(offset, next)| {
                offset != 0 && (is_han(next) || word[..offset].ends_with(is_han))
            })
            .map(|(offset, _)| offset)
            .chain(std::iter::once(word.len()))
            .rev()
            .find(|offset| self.is_known_segment(&word[..*offset]))
    }

    fn is_known_segment(&self, word: &str) -> bool {
        let word = normalize(word);
        !word.is_empty() && self.terms.contains(word.as_str())
    }
}

fn is_han(ch: char) -> bool {
    matches!(
        ch,
        '\u{3400}'..='\u{4dbf}'
            | '\u{4e00}'..='\u{9fff}'
            | '\u{f900}'..='\u{faff}'
            | '\u{20000}'..='\u{2fa1f}'
            | '\u{30000}'..='\u{3347f}'
    )
}

fn append_query_segment(mut query: String, segment: &str) -> String {
    if !query.is_empty() {
        query.push(char::from(32));
    }
    query.push_str(segment);
    query
}

impl Row {
    fn new(zh: String, en: String, aliases: &str, tags: &str) -> Self {
        Self {
            zh: normalize(&zh).into(),
            en: normalize(&en).into(),
            zh_name: (!zh.is_empty()).then(|| zh.into_boxed_str()),
            en_name: (!en.is_empty()).then(|| en.into_boxed_str()),
            aliases: aliases
                .split(['/', '|', ',', '，'])
                .map(normalize)
                .filter(|alias| !alias.is_empty())
                .map(Arc::from)
                .collect(),
            tags: tags
                .split('|')
                .map(normalize)
                .filter(|tag| !tag.is_empty())
                .map(Arc::from)
                .collect(),
        }
    }

    fn terms(&self) -> impl Iterator<Item = &Arc<str>> {
        [&self.zh, &self.en]
            .into_iter()
            .chain(&self.aliases)
            .chain(&self.tags)
            .filter(|value| !value.is_empty())
    }

    fn matching_tier(&self, query: &str) -> Option<Tier> {
        if self.aliases.iter().any(|alias| alias.as_ref() == query) {
            return Some(Tier::Abbreviation);
        }
        if self.zh.as_ref() == query || self.en.as_ref() == query {
            return Some(Tier::Name);
        }
        if self.zh.starts_with(query) {
            return Some(Tier::ChinesePrefix);
        }
        if self.tags.iter().any(|tag| tag.as_ref() == query) {
            return Some(Tier::Tag);
        }
        (self.zh.contains(query) || self.en.contains(query)).then_some(Tier::Contains)
    }
}

fn best_match<'a>(
    query: &str,
    segments: &[String],
    project: &'a ProjectRef,
    rows: &'a [Arc<Row>],
) -> Option<Hit<'a>> {
    let mut best: Option<Hit<'_>> = None;
    for row in rows {
        let Some(tier) = row
            .matching_tier(query)
            .or_else(|| mixed_tier(row, segments))
        else {
            continue;
        };
        if best.is_none_or(|hit| tier < hit.tier) {
            best = Some(Hit {
                project,
                names: row.names(),
                tier,
            });
        }
    }
    best
}

fn mixed_tier(row: &Row, segments: &[String]) -> Option<Tier> {
    if segments.len() < 2 {
        return None;
    }
    segments
        .iter()
        .try_fold(Tier::Abbreviation, |tier, segment| {
            Some(tier.max(row.matching_tier(segment)?))
        })
}

fn normalize(value: &str) -> String {
    if is_nfkc_quick(value.chars()) == IsNormalized::Yes {
        return normalized_term(value.chars());
    }
    normalized_term(value.nfkc())
}

fn normalized_term(chars: impl Iterator<Item = char>) -> String {
    chars
        .flat_map(char::to_lowercase)
        .filter(|ch| ch.is_alphanumeric())
        .collect()
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/content/content_names/src/lib.rs"]
mod tests;
