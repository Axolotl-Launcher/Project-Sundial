// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Date headers and thumbnail rows share a single virtual scroll surface.
use super::{Order, RootView, Screenshot, card};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, Button, Context, DesignIcon, Div, ElementId, IntoElement, PageLayout, Pixels,
    Scrollbar, div, h_flex,
    library::{Tone, button},
    px, size, v_virtual_list,
};
use jiff::{Timestamp, civil::Date, tz::TimeZone};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    rc::Rc,
};

type Day = Option<Date>;

#[derive(Default)]
pub(super) struct Timeline {
    flat: bool,
    sections: Vec<(Day, Range<usize>)>,
    closed: BTreeSet<Day>,
}

enum Row {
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

    fn toggle(&mut self, day: Day) {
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

    fn rows(&self, count: usize, columns: usize) -> Vec<Row> {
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

fn day_selector(day: Day, today: Date) -> String {
    if day == Some(today) {
        "screenshots-day-today".into()
    } else {
        format!("screenshots-day-{day:?}")
    }
}

fn date_label(day: Day, today: Date, cx: &App) -> String {
    match day {
        None => tr(cx, "screenshots.unknown-date").to_owned(),
        Some(date) if date == today => tr(cx, "screenshots.today").to_owned(),
        Some(date) if Some(date) == today.yesterday().ok() => {
            tr(cx, "screenshots.yesterday").to_owned()
        }
        Some(date) => date.to_string(),
    }
}

#[derive(Clone, Copy)]
struct Grid {
    layout: PageLayout,
    columns: usize,
    row_height: Pixels,
    today: Date,
}

impl Grid {
    fn new(layout: PageLayout) -> Self {
        let width = f32::from(layout.content_width());
        let columns = ((width / 258.).floor() as usize).max(1);
        let card_width = (width + 12.) / columns as f32 - 12.;
        Self {
            layout,
            columns,
            row_height: px(card_width * 9. / 16. + 12.),
            today: TimeZone::system().to_datetime(Timestamp::now()).date(),
        }
    }
}

const HEADER: Pixels = px(42.);

impl RootView {
    pub(super) fn timeline_button(&self, compact: bool, cx: &Context<'_, Self>) -> Button {
        let enabled = !self.screenshots.timeline.flat;
        let tone = if enabled { Tone::Subtle } else { Tone::Normal };
        button("screenshots-date", tone, cx)
            .debug_selector(|| "screenshots-date".into())
            .accessibility_label(tr(cx, "screenshots.date"))
            .tooltip(tr(cx, "screenshots.date"))
            .when(compact, |button| button.icon(DesignIcon::CalendarDays))
            .when(!compact, |button| button.label(tr(cx, "screenshots.date")))
            .toggled(enabled)
            .on_click(cx.listener(move |view, _, _, cx| {
                view.screenshots.timeline.flat = enabled;
                view.filter_screenshots(cx);
            }))
    }

    pub(super) fn screenshot_grid(&self, layout: PageLayout, cx: &Context<'_, Self>) -> Div {
        let grid = Grid::new(layout);
        let state = &self.screenshots;
        let rows = state.timeline.rows(state.visible.len(), grid.columns);
        let heights = rows
            .iter()
            .map(|row| {
                let height = match row {
                    Row::Heading(..) => HEADER,
                    Row::Pictures(_) => grid.row_height,
                };
                size(layout.content_width(), height)
            })
            .collect();
        let cards = super::marquee::Cards::default();
        let painted = cards.clone();
        let list = v_virtual_list(
            cx.entity(),
            "screenshots-grid",
            Rc::new(heights),
            move |view, range, _, cx| {
                range
                    .filter_map(|index| rows.get(index))
                    .map(|row| view.timeline_row(row, grid, &painted, cx))
                    .collect()
            },
        )
        .track_scroll(&state.scroll)
        .size_full();
        let surface = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .px(layout.inset())
            .child(list)
            .child(
                div()
                    .absolute()
                    .right_0()
                    .top_0()
                    .bottom_0()
                    .w(Scrollbar::width())
                    .child(Scrollbar::vertical(&state.scroll).viewport_from_layout()),
            );
        state.marquee(cards, surface, layout.inset(), cx)
    }

    fn timeline_row(
        &self,
        row: &Row,
        grid: Grid,
        painted: &super::marquee::Cards,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let state = &self.screenshots;
        let span = match row {
            Row::Pictures(span) => span,
            Row::Heading(day, range) => {
                return self
                    .timeline_heading(*day, range.clone(), grid.today, cx)
                    .into_any_element();
            }
        };
        let cards = span.clone().filter_map(|position| {
            let shot = state.at(position)?;
            Some(card(shot, position, state, cx))
        });
        let row = div()
            .grid()
            .grid_cols(u16::try_from(grid.columns).unwrap_or(1))
            .w(grid.layout.content_width())
            .h(grid.row_height)
            .pb(px(12.))
            .gap(px(12.))
            .children(cards);
        painted.row(span.start, row).into_any_element()
    }

    fn timeline_heading(
        &self,
        day: Day,
        range: Range<usize>,
        today: Date,
        cx: &Context<'_, Self>,
    ) -> Div {
        let closed = self.screenshots.timeline.closed.contains(&day);
        let label = date_label(day, today, cx);
        let count = range.len();
        let icon = if closed {
            DesignIcon::ChevronRight
        } else {
            DesignIcon::ChevronDown
        };
        let toggle = button(
            ElementId::from(format!("screenshots-day-{day:?}")),
            Tone::Plain,
            cx,
        )
        .debug_selector(move || day_selector(day, today))
        .icon(icon)
        .label(format!("{label}  ·  {count}"))
        .on_click(cx.listener(move |view, _, _, cx| {
            view.screenshots.timeline.toggle(day);
            view.screenshots.prune_selection();
            cx.notify();
        }));
        h_flex()
            .w_full()
            .h(HEADER)
            .justify_between()
            .child(toggle)
            .when(!closed, |row| row.child(self.select_day_button(range, cx)))
    }

    fn select_day_button(&self, range: Range<usize>, cx: &Context<'_, Self>) -> Button {
        let selected = range
            .clone()
            .all(|i| self.screenshots.selection.contains(i));
        let key = if selected {
            "screenshots.clear-day"
        } else {
            "screenshots.select-day"
        };
        let start = range.start;
        button(
            ElementId::named_usize("screenshots-select-day", start),
            Tone::Plain,
            cx,
        )
        .debug_selector(move || format!("screenshots-select-day-{start}"))
        .label(tr(cx, key))
        .on_click(cx.listener(move |view, _, _, cx| {
            view.screenshots.toggle_day(range.clone());
            cx.notify();
        }))
    }
}
