// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Section headers and thumbnail rows share a single virtual scroll surface.
use super::{
    Screenshot, Screenshots,
    timeline::{Row, Section},
};
use crate::i18n::tr;
use axlauncher_ui as gpui;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, Context, DesignIcon, Div, ElementId, IntoElement,
    PageLayout, Pixels, RenderOnce, Scrollbar, Window, artwork_shadow, div, h_flex,
    kit::base::{Transition, transition},
    library::{self, Tone, button},
    motion, px, size, v_flex, v_virtual_list,
};
use jiff::{Timestamp, civil::Date, tz::TimeZone};
use std::{ops::Range, rc::Rc, time::Duration};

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
const HOVER_DELAY: Duration = Duration::from_millis(500);
const HOVER_GROWTH: Pixels = px(9.);
const HEIGHT_RATIO: f32 = 9. / 16.;

impl Screenshots {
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
        div()
            .id(ElementId::Name(shot.key().into()))
            .debug_selector(|| format!("screenshot:{}", shot.name()))
            .group("screenshot")
            .relative()
            .size_full()
            .min_w_0()
            .min_h_0()
            .cursor_pointer()
            .child(CardFace {
                thumbnail: self.thumbnail(position, cx),
                name: shot.name().to_owned(),
                instance: shot.instance().name().to_owned(),
            })
            .child(self.selection_toggle(position, cx))
            .on_click(cx.listener(move |view, event, window, cx| {
                view.click_screenshot(position, event, window, cx);
            }))
            .into_any_element()
    }
}

#[derive(IntoElement)]
struct CardFace {
    thumbnail: AnyElement,
    name: String,
    instance: String,
}

fn hover_growth(hovered: bool, window: &mut Window, cx: &mut App) -> Pixels {
    let (target, timing) = if hovered && !cx.reduce_motion() {
        (
            HOVER_GROWTH,
            Transition::new(motion::ENTER_DURATION).delay(HOVER_DELAY),
        )
    } else {
        (Pixels::ZERO, Transition::new(motion::EXIT_DURATION))
    };
    transition("thumbnail-growth", target, timing, window, cx)
}

impl RenderOnce for CardFace {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let hovered = window.use_keyed_state("hovered", cx, |_, _| false);
        let over = *hovered.read(cx);
        let progress = motion::surface_progress("caption", over, window, cx);
        let x = hover_growth(over, window, cx);
        let y = x * HEIGHT_RATIO;
        let face = div()
            .absolute()
            .left(-x)
            .right(-x)
            .top(-y)
            .bottom(-y)
            .rounded(super::CARD_RADIUS)
            .overflow_hidden()
            .bg(library::surface(cx))
            .when(x > Pixels::ZERO, |card| {
                let mut shadows = artwork_shadow(cx);
                shadows
                    .iter_mut()
                    .for_each(|shadow| shadow.color = shadow.color.opacity(x / HOVER_GROWTH));
                card.shadow(shadows)
            })
            .child(self.thumbnail)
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
            });
        // Keep hit testing and selection stable while the image grows into the grid gaps.
        div()
            .id("card-face")
            .absolute()
            .inset_0()
            .on_hover(move |over, _, cx| hovered.write(cx, *over))
            .child(face)
    }
}
