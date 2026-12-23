// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Grouping preserves the chosen file order within each section.
use super::{Order, Screenshot};
use jiff::{Timestamp, civil::Date, tz::TimeZone};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Grouping {
    #[default]
    Date,
    Instance,
    None,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Section {
    Day(Date),
    UnknownDate,
    Instance { name: String, key: String },
}

#[derive(Default)]
pub(super) struct Timeline {
    sections: Vec<(Section, Range<usize>)>,
    closed: BTreeSet<Section>,
}

pub(super) enum Row {
    Heading(Section, Range<usize>),
    Pictures(Range<usize>),
}

fn section_for(shot: &Screenshot, grouping: Grouping, zone: &TimeZone) -> Section {
    if grouping == Grouping::Instance {
        // A shared directory contributes each capture only once, under its owner.
        let owner = shot.instance();
        return Section::Instance {
            name: owner.name().to_owned(),
            key: owner.preference_key(),
        };
    }
    shot.modified()
        .and_then(|time| Timestamp::try_from(time).ok())
        .map_or(Section::UnknownDate, |time| {
            Section::Day(zone.to_datetime(time).date())
        })
}

impl Timeline {
    pub(super) fn arrange(
        &mut self,
        visible: &mut [usize],
        shots: &[Screenshot],
        grouping: Grouping,
        order: Order,
    ) {
        self.sections.clear();
        if grouping == Grouping::None {
            return;
        }
        let zone = TimeZone::system();
        let mut groups = BTreeMap::<Section, Vec<usize>>::new();
        for &index in visible.iter() {
            let section = section_for(&shots[index], grouping, &zone);
            groups.entry(section).or_default().push(index);
        }
        let unknown = groups.remove(&Section::UnknownDate);
        let mut groups: Vec<_> = groups.into_iter().collect();
        if grouping == Grouping::Date && order != Order::Oldest {
            groups.reverse();
        }
        if let Some(indices) = unknown {
            groups.push((Section::UnknownDate, indices));
        }
        let mut start = 0;
        for (section, indices) in groups {
            let span = start..start + indices.len();
            visible[span.clone()].copy_from_slice(&indices);
            start = span.end;
            self.sections.push((section, span));
        }
    }

    pub(super) fn expanded(&self, count: usize) -> impl Iterator<Item = usize> {
        let flat = 0..if self.sections.is_empty() { count } else { 0 };
        flat.chain(
            self.sections
                .iter()
                .flat_map(|(section, span)| self.expanded_span(section, span)),
        )
    }

    fn expanded_span(&self, section: &Section, span: &Range<usize>) -> Range<usize> {
        if self.collapsed(section) {
            return 0..0;
        }
        span.clone()
    }

    pub(super) fn collapsed(&self, section: &Section) -> bool {
        self.closed.contains(section)
    }

    pub(super) fn toggle(&mut self, section: &Section) {
        if !self.closed.remove(section) {
            self.closed.insert(section.clone());
        }
    }

    pub(super) fn rows(&self, count: usize, columns: usize) -> Vec<Row> {
        if self.sections.is_empty() {
            return pictures(0..count, columns).collect();
        }
        let mut rows = Vec::new();
        for (section, range) in &self.sections {
            rows.push(Row::Heading(section.clone(), range.clone()));
            rows.extend(pictures(self.expanded_span(section, range), columns));
        }
        rows
    }
}

fn pictures(span: Range<usize>, columns: usize) -> impl Iterator<Item = Row> {
    let end = span.end;
    span.step_by(columns)
        .map(move |start| Row::Pictures(start..(start + columns).min(end)))
}
