// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Date headers and thumbnail rows share a single virtual scroll surface.
use super::{
    Screenshot, Screenshots,
    timeline::{Day, Row},
};
use crate::i18n::tr;
use axlauncher_ui as gpui;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, Context, DesignIcon, Div, ElementId, IntoElement,
    PageLayout, Pixels, RenderOnce, Scrollbar, Window, div, h_flex,
    library::{self, Tone, button},
    motion, px, size, v_flex, v_virtual_list,
};
use jiff::{Timestamp, civil::Date, tz::TimeZone};
use std::{ops::Range, rc::Rc};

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

impl Screenshots {
    pub(super) fn timeline_button(&self, compact: bool, cx: &Context<'_, Self>) -> Button {
        let enabled = self.timeline.grouped();
        let tone = if enabled { Tone::Subtle } else { Tone::Normal };
        button("screenshots-date", tone, cx)
            .debug_selector(|| "screenshots-date".into())
            .accessibility_label(tr(cx, "screenshots.date"))
            .tooltip(tr(cx, "screenshots.date"))
            .when(compact, |button| button.icon(DesignIcon::CalendarDays))
            .when(!compact, |button| button.label(tr(cx, "screenshots.date")))
            .toggled(enabled)
            .on_click(cx.listener(move |view, _, _, cx| {
                view.timeline.switch_grouping(&mut view.order);
                view.filter_screenshots(cx);
            }))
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
                    .child(Scrollbar::vertical(&self.scroll).viewport_from_layout()),
            );
        self.marquee(cards, surface, layout.inset(), cx)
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
            Row::Heading(day, range) => {
                return self
                    .timeline_heading(*day, range.clone(), grid.today, cx)
                    .into_any_element();
            }
        };
        let cards = span.clone().filter_map(|position| {
            let shot = self.at(position)?;
            Some(self.card(shot, position, cx))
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
        let closed = self.timeline.collapsed(day);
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
            view.timeline.toggle(day);
            view.prune_selection();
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
        let selected = range.clone().all(|i| self.selection.contains(i));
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
            view.toggle_day(range.clone());
            cx.notify();
        }))
    }
}

impl Screenshots {
    fn click_screenshot(
        &mut self,
        position: usize,
        event: &axlauncher_ui::ClickEvent,
        window: &mut axlauncher_ui::Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let axlauncher_ui::ClickEvent::Mouse(click) = event
            && super::marquee::moved(click.down.position, click.up.position)
        {
            return;
        }
        let modifiers = event.modifiers();
        if modifiers.control || modifiers.platform || modifiers.shift || self.selection.active() {
            self.select(position, modifiers.shift);
            cx.notify();
        } else {
            self.view_screenshot(position, window, cx);
        }
    }

    fn card(
        &self,
        shot: &Screenshot,
        position: usize,
        cx: &Context<'_, Screenshots>,
    ) -> AnyElement {
        let selected = self.instance.as_deref();
        let instance = shot
            .instances()
            .find(|entry| selected.is_some_and(|key| entry.preference_key() == key))
            .unwrap_or_else(|| shot.instance());
        div()
            .id(ElementId::Name(shot.key().into()))
            .debug_selector(|| format!("screenshot:{}", shot.name()))
            .group("screenshot")
            .relative()
            .size_full()
            .min_w_0()
            .min_h_0()
            .rounded(super::CARD_RADIUS)
            .overflow_hidden()
            .bg(library::surface(cx))
            .cursor_pointer()
            .child(self.thumbnail(position, cx))
            .child(CardOverlay {
                name: shot.name().to_owned(),
                instance: instance.name().to_owned(),
                toggle: self.selection_toggle(position, cx),
            })
            .on_click(cx.listener(move |view, event, window, cx| {
                view.click_screenshot(position, event, window, cx);
            }))
            .into_any_element()
    }
}

#[derive(IntoElement)]
struct CardOverlay {
    name: String,
    instance: String,
    toggle: Div,
}

impl RenderOnce for CardOverlay {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let hovered = window.use_keyed_state("hovered", cx, |_, _| false);
        let progress = motion::surface_progress("caption", *hovered.read(cx), window, cx);
        div()
            .id("card-overlay")
            .absolute()
            .inset_0()
            .on_hover(move |over, _, cx| hovered.write(cx, *over))
            .when_some(progress, |overlay, progress| {
                overlay.child(
                    v_flex()
                        .debug_selector(|| format!("caption:{}", self.name))
                        .absolute()
                        .bottom(px(-16.) * (1. - progress))
                        .opacity(progress)
                        .rounded_b(super::CARD_RADIUS)
                        .w_full()
                        .px_3()
                        .py_2()
                        .bg(library::surface(cx).opacity(0.94))
                        .child(div().truncate().text_sm().child(self.name))
                        .child(
                            div()
                                .truncate()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(self.instance),
                        ),
                )
            })
            .child(self.toggle)
    }
}
