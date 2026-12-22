// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Date headers and thumbnail rows share a single virtual scroll surface.
use super::{Order, Screenshot};
use jiff::{Timestamp, civil::Date, tz::TimeZone};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};
pub(super) type Day = Option<Date>;

#[derive(Default)]
pub(super) struct Timeline {
    flat: bool,
    sections: Vec<(Day, Range<usize>)>,
    closed: BTreeSet<Day>,
}

pub(super) enum Row {
    Heading(Day, Range<usize>),
    Pictures(Range<usize>),
}

fn by_date(visible: &[usize], shots: &[Screenshot], order: Order) -> Vec<(Day, Vec<usize>)> {
    let zone = TimeZone::system();
    let mut days = BTreeMap::<Date, Vec<usize>>::new();
    let mut unknown = Vec::new();
    for &index in visible {
        let stamp = shots[index]
            .modified()
            .and_then(|time| Timestamp::try_from(time).ok());
        match stamp {
            Some(time) => days
                .entry(zone.to_datetime(time).date())
                .or_default()
                .push(index),
            None => unknown.push(index),
        }
    }
    // The existing file ordering remains stable within each local calendar day.
    let mut days: Vec<_> = days
        .into_iter()
        .map(|(date, ids)| (Some(date), ids))
        .collect();
    if order != Order::Oldest {
        days.reverse();
    }
    if !unknown.is_empty() {
        days.push((None, unknown));
    }
    days
}

impl Timeline {
    pub(super) fn arrange(&mut self, visible: &mut [usize], shots: &[Screenshot], order: Order) {
        self.sections.clear();
        if order == Order::Name {
            self.flat = true;
        }
        if self.flat {
            return;
        }
        let mut start = 0;
        for (day, indices) in by_date(visible, shots, order) {
            let span = start..start + indices.len();
            visible[span.clone()].copy_from_slice(&indices);
            start = span.end;
            self.sections.push((day, span));
        }
    }

    pub(super) fn expanded(&self, count: usize) -> impl Iterator<Item = usize> {
        let flat = 0..if self.flat { count } else { 0 };
        flat.chain(
            self.sections
                .iter()
                .filter(|(day, _)| !self.closed.contains(day))
                .flat_map(|(_, span)| span.clone()),
        )
    }

    pub(super) fn grouped(&self) -> bool {
        !self.flat
    }

    pub(super) fn switch_grouping(&mut self, order: &mut Order) {
        if *order == Order::Name {
            *order = Order::Newest;
        }
        self.flat = !self.flat;
    }

    pub(super) fn collapsed(&self, day: Day) -> bool {
        self.closed.contains(&day)
    }

    pub(super) fn toggle(&mut self, day: Day) {
        if !self.closed.remove(&day) {
            self.closed.insert(day);
        }
    }

    fn section_rows(
        &self,
        day: Day,
        range: Range<usize>,
        columns: usize,
    ) -> impl Iterator<Item = Row> {
        let span = if self.closed.contains(&day) {
            0..0
        } else {
            range
        };
        pictures(span, columns)
    }

    pub(super) fn rows(&self, count: usize, columns: usize) -> Vec<Row> {
        if self.flat {
            return pictures(0..count, columns).collect();
        }
        let mut rows = Vec::new();
        for (day, range) in &self.sections {
            rows.push(Row::Heading(*day, range.clone()));
            rows.extend(self.section_rows(*day, range.clone(), columns));
        }
        rows
    }
}

fn pictures(span: Range<usize>, columns: usize) -> impl Iterator<Item = Row> {
    let end = span.end;
    span.step_by(columns)
        .map(move |start| Row::Pictures(start..(start + columns).min(end)))
}
