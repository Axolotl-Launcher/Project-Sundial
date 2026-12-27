// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Section headers and thumbnail rows share a single virtual scroll surface.
use super::{
    Screenshots,
    card::{HEIGHT_RATIO, HOVER_GROWTH},
    timeline::{Row, Section},
};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, Button, Context, DesignIcon, Div, ElementId, IntoElement, PageLayout, Pixels,
    Scrollbar, div, h_flex,
    library::{Tone, button},
    px, size, v_virtual_list,
};
use jiff::{Timestamp, civil::Date, tz::TimeZone};
use std::{collections::BTreeSet, ops::Range, rc::Rc};

fn section_label(section: &Section, today: Date, cx: &App) -> String {
    match section {
        Section::Instance { name, .. } => name.clone(),
        Section::UnknownDate => tr(cx, "screenshots.unknown-date").to_owned(),
        Section::Day(date) if *date == today => tr(cx, "screenshots.today").to_owned(),
        Section::Day(date) if Some(*date) == today.yesterday().ok() => {
            tr(cx, "screenshots.yesterday").to_owned()
        }
        Section::Day(date) => date.to_string(),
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
            row_height: px(card_width * HEIGHT_RATIO + 12.),
            today: TimeZone::system().to_datetime(Timestamp::now()).date(),
        }
    }
}

const HEADER: Pixels = px(42.);

impl Screenshots {
    fn prepare_thumbnails<'a>(
        &mut self,
        rows: impl Iterator<Item = &'a Row>,
        cx: &mut Context<'_, Self>,
    ) {
        let indices: BTreeSet<_> = rows
            .filter_map(|row| match row {
                Row::Pictures(span) => self.visible.get(span.clone()),
                Row::Heading(..) => None,
            })
            .flatten()
            .copied()
            .collect();
        self.thumbnails.update(cx, |cache, cx| {
            cache.prepare(
                indices,
                |i| self.gallery.screenshots[i].thumbnail(&self.events),
                cx,
            );
        });
    }

    pub(super) fn screenshot_grid(&self, layout: PageLayout, cx: &Context<'_, Self>) -> Div {
        let grid = Grid::new(layout);
        let rows = self.timeline.rows(self.visible.len(), grid.columns);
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
                view.prepare_thumbnails(range.clone().filter_map(|i| rows.get(i)), cx);
                range
                    .filter_map(|index| rows.get(index))
                    .map(|row| view.timeline_row(row, grid, &painted, cx))
                    .collect()
            },
        )
        .track_scroll(&self.scroll)
        .size_full()
        .px(layout.inset())
        .when(self.grouping == super::Grouping::None, |list| {
            list.pt(HOVER_GROWTH * HEIGHT_RATIO)
        });
        let surface = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(list)
            .child(
                div()
                    .absolute()
                    .right_0()
                    .top_0()
                    .bottom_0()
                    .w(Scrollbar::width())
                    .child(Scrollbar::vertical(&self.scroll).viewport_from_layout()),
            );
        self.marquee(cards, surface, cx)
    }

    fn timeline_row(
        &self,
        row: &Row,
        grid: Grid,
        painted: &super::marquee::Cards,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let span = match row {
            Row::Pictures(span) => span,
            Row::Heading(section, range) => {
                return self
                    .timeline_heading(section, range.clone(), grid.today, cx)
                    .into_any_element();
            }
        };
        let cards = span.clone().filter_map(|position| {
            let shot = self.at(position)?;
            Some(self.card(shot, position, painted, cx))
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
        section: &Section,
        range: Range<usize>,
        today: Date,
        cx: &Context<'_, Self>,
    ) -> Div {
        let closed = self.timeline.collapsed(section);
        let label = section_label(section, today, cx);
        let section = section.clone();
        let count = range.len();
        let icon = if closed {
            DesignIcon::ChevronRight
        } else {
            DesignIcon::ChevronDown
        };
        let id = ElementId::from(format!("screenshots-section-{section:?}"));
        let toggle = button(id, Tone::Plain, cx)
            .debug_selector(|| match &section {
                Section::Day(date) if *date == today => "screenshots-day-today".into(),
                Section::Instance { name, .. } => format!("screenshots-instance:{name}"),
                _ => format!("screenshots-{section:?}"),
            })
            .min_w_0()
            .flex_shrink_1()
            .icon(icon)
            .label(format!("{label}  ·  {count}"))
            .tooltip(label)
            .on_click(cx.listener(move |view, _, _, cx| {
                view.timeline.toggle(&section);
                view.prune_selection();
                cx.notify();
            }));
        h_flex()
            .w_full()
            .h(HEADER)
            .justify_between()
            .child(toggle)
            .when(!closed, |row| {
                row.child(self.select_section_button(range, cx))
            })
    }

    fn select_section_button(&self, range: Range<usize>, cx: &Context<'_, Self>) -> Button {
        let selected = range.clone().all(|i| self.selection.contains(i));
        let key = if selected {
            "screenshots.clear-section"
        } else {
            "screenshots.select-section"
        };
        let start = range.start;
        button(
            ElementId::named_usize("screenshots-select-section", start),
            Tone::Plain,
            cx,
        )
        .debug_selector(move || format!("screenshots-select-section-{start}"))
        .label(tr(cx, key))
        .on_click(cx.listener(move |view, _, _, cx| {
            view.toggle_section(range.clone());
            cx.notify();
        }))
    }
}
