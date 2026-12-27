// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Split sessions at local midnight before deriving calendar and weekly totals.
use super::{RootView, info};
use crate::i18n::tr;
use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_ui::{
    ActiveTheme, App, Context, DesignIcon, Disableable, Div, FontWeight, Hsla, IntoElement,
    SurfaceLevels, div, h_flex, library, prelude::*, px, quiet_tooltip, rgb, v_flex,
};
use jiff::{Timestamp, ToSpan, civil::Date, tz::TimeZone};
use std::collections::BTreeMap;

pub(super) mod calendar;

#[derive(Default)]
struct DayPlay {
    seconds: u64,
    last_end: u64,
}

#[derive(Default)]
pub(super) struct Stats {
    days: BTreeMap<Date, u64>,
    instances: BTreeMap<std::path::PathBuf, (String, BTreeMap<Date, DayPlay>)>,
}
impl Stats {
    pub(super) fn collect<'a>(instances: impl Iterator<Item = &'a Instance>) -> Self {
        let mut stats = Self::default();
        let zone = TimeZone::system();
        for entry in instances {
            stats.add(entry, &zone);
        }
        stats
    }
    fn add(&mut self, instance: &Instance, zone: &TimeZone) {
        let Some(time) = instance.playtime() else {
            return;
        };
        let mut days = BTreeMap::new();
        for &(start, seconds) in time.sessions {
            split(&mut days, zone, start, seconds);
        }
        for (&date, play) in &days {
            *self.days.entry(date).or_default() += play.seconds;
        }
        self.instances.insert(
            instance.location().directory().to_owned(),
            (instance.name().to_owned(), days),
        );
    }
    pub(super) fn played_on<'a>(
        &self,
        date: Date,
        entries: impl Iterator<Item = &'a Instance>,
    ) -> Vec<(&'a Instance, u64)> {
        let mut rows: Vec<_> = entries
            .filter_map(|entry| {
                let (_, days) = self.instances.get(entry.location().directory())?;
                Some((entry, days.get(&date)?))
            })
            .collect();
        rows.sort_by_key(|(_, play)| std::cmp::Reverse(play.last_end));
        rows.into_iter()
            .map(|(entry, play)| (entry, play.seconds))
            .collect()
    }
    fn favorite(&self, monday: Date, today: Date) -> Option<&str> {
        self.instances
            .values()
            .map(|(name, days)| {
                (
                    name.as_str(),
                    days.range(monday..=today)
                        .map(|(_, v)| v.seconds)
                        .sum::<u64>(),
                )
            })
            .filter(|(_, v)| *v > 0)
            .max_by_key(|(_, v)| *v)
            .map(|(name, _)| name)
    }
    pub(super) fn at(&self, date: Date) -> u64 {
        self.days.get(&date).copied().unwrap_or_default()
    }
}

fn split(days: &mut BTreeMap<Date, DayPlay>, zone: &TimeZone, start: u64, seconds: u64) {
    let mut cursor = start;
    let end = start.saturating_add(seconds.min(366 * 86400));
    while cursor < end {
        let Some(stamp) = i64::try_from(cursor)
            .ok()
            .and_then(|v| Timestamp::from_second(v).ok())
        else {
            break;
        };
        let date = zone.to_datetime(stamp).date();
        let Ok(next) = date
            .tomorrow()
            .and_then(|d| d.to_zoned_datetime(zone.clone()))
        else {
            break;
        };
        let until = end.min(next.timestamp().as_second().max(0) as u64);
        if until <= cursor {
            break;
        }
        let play = days.entry(date).or_default();
        play.seconds += until - cursor;
        play.last_end = play.last_end.max(until);
        cursor = until;
    }
}
pub(super) fn duration(t: u64) -> String {
    if t < 60 {
        format!("{t}s")
    } else if t < 3600 {
        format!("{}m", t / 60)
    } else {
        format!("{}h {:02}m", t / 3600, t / 60 % 60)
    }
}
pub(super) fn caption(text: impl Into<axlauncher_ui::SharedString>, cx: &App) -> Div {
    div()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}
fn figure(text: String) -> Div {
    div()
        .text_size(px(22.))
        .font_weight(FontWeight::EXTRA_BOLD)
        .child(text)
}
pub(super) fn weekdays(cx: &App) -> impl Iterator<Item = &'static str> {
    tr(cx, "home.weekdays").split_whitespace()
}

impl RootView {
    pub(super) fn calendar(&self, today: Date, cx: &Context<'_, Self>) -> Div {
        let selected = self.home.widgets.calendar_day.unwrap_or(today);
        let month = selected.first_of_month();
        let heading = h_flex()
            .gap_1()
            .h(px(28.))
            .child(
                axlauncher_ui::Icon::new(DesignIcon::Calendar)
                    .size(px(17.))
                    .text_color(cx.theme().sidebar_foreground),
            )
            .child(
                div()
                    .ml_1()
                    .flex_1()
                    .font_weight(FontWeight::BOLD)
                    .child(month.strftime(tr(cx, "home.month")).to_string()),
            )
            .child(Self::month_button(today, 0, cx))
            .child(Self::month_button(month, -1, cx))
            .child(Self::month_button(month, 1, cx).disabled(month >= today.first_of_month()));
        let facts = self.home.stats.month_facts(month, cx);
        info::card(cx)
            .p(px(14.))
            .gap(px(4.))
            .debug_selector(|| "home-calendar-card".into())
            .child(heading)
            .child(facts)
            .child(calendar::calendar_grid(
                &self.home.stats,
                selected,
                today,
                cx,
            ))
            .child(calendar::day_details(
                self,
                selected,
                self.home.stats.at(selected),
                cx,
            ))
    }

    pub(super) fn insights(&self, today: Date, cx: &Context<'_, Self>) -> Div {
        let table = self.home.widgets.table;
        let toggle = library::icon_button(
            "weekly-table",
            DesignIcon::LayoutGrid,
            tr(cx, "home.table"),
            cx,
        )
        .toggled(table)
        .on_click(cx.listener(|view, _, _, cx| {
            view.home.widgets.table = !view.home.widgets.table;
            cx.notify();
        }));
        let heading = info::card_heading(
            DesignIcon::ChartColumn,
            tr(cx, "home.insights"),
            toggle.into_any_element(),
            cx,
        );
        self.home.stats.insights(heading, today, table, cx)
    }
    fn month_button(month: Date, step: i32, cx: &Context<'_, Self>) -> axlauncher_ui::Button {
        let (id, icon) = match step {
            -1 => ("home.prev-month", DesignIcon::ChevronLeft),
            0 => ("home.back-today", DesignIcon::RotateCcw),
            _ => ("home.next-month", DesignIcon::ChevronRight),
        };
        library::button(id, library::Tone::Plain, cx)
            .icon(icon)
            .tooltip(tr(cx, id))
            .accessibility_label(tr(cx, id))
            .debug_selector(move || id.into())
            .size(px(26.))
            .px_0()
            .on_click(cx.listener(move |root, _, _, cx| {
                root.select_calendar_day(month.saturating_add(step.months()));
                cx.notify();
            }))
    }

    pub(super) fn select_calendar_day(&mut self, date: Date) {
        self.home.widgets.calendar_day = Some(date);
    }
}

impl Stats {
    fn month_facts(&self, month: Date, cx: &App) -> Div {
        let played = self.days.range(month..=month.last_of_month());
        let total = played.clone().map(|(_, v)| v).sum::<u64>();
        let count = played.count();
        let metric = |value, key| {
            h_flex()
                .items_end()
                .gap_1()
                .child(figure(value).text_size(px(26.)).line_height(px(32.)))
                .child(
                    caption(tr(cx, key), cx)
                        .pb_1()
                        .font_weight(FontWeight::SEMIBOLD),
                )
        };
        h_flex()
            .gap_4()
            .child(metric(
                format!("{:.1}", total as f64 / 3600.),
                "home.month-time",
            ))
            .child(metric(count.to_string(), "home.days"))
    }
    fn insights(&self, heading: Div, today: Date, table: bool, cx: &App) -> Div {
        let monday = today.saturating_sub(today.weekday().to_monday_zero_offset().days());
        let pairs: [(u64, u64); 7] = std::array::from_fn(|i| {
            let d = monday.saturating_add((i as i32).days());
            (self.at(d.saturating_sub(7.days())), self.at(d))
        });
        let total = pairs.iter().map(|(_, v)| v).sum::<u64>();
        let last = pairs.iter().map(|(v, _)| v).sum::<u64>();
        let change = if last > 0 {
            format!("{:+.0}%", 100. * (total as f64 / last as f64 - 1.))
        } else {
            "—".into()
        };
        let overview = h_flex()
            .gap_3()
            .child(figure(duration(total)))
            .child(caption(format!("{} {change}", tr(cx, "home.change")), cx));
        let chart = if table {
            weekly_table(&pairs, cx)
        } else {
            weekly_plot(&pairs, cx)
        };
        let avg = duration(total / today.weekday().to_monday_one_offset() as u64);
        let most = self.favorite(monday, today).unwrap_or("—");
        let footer = format!(
            "{} {avg}  ·  {} {most}",
            tr(cx, "home.average"),
            tr(cx, "home.most")
        );
        info::card(cx)
            .debug_selector(|| "home-insights-card".into())
            .gap_2()
            .child(heading)
            .child(
                v_flex()
                    .flex_grow(1.)
                    .justify_between()
                    .gap_2()
                    .child(overview)
                    .child(chart),
            )
            .child(info::footer(cx).child(caption(footer, cx).truncate()))
    }
}

fn weekly_plot(pairs: &[(u64, u64); 7], cx: &App) -> Div {
    let peak = pairs
        .iter()
        .map(|(a, b)| a.max(b))
        .max()
        .copied()
        .unwrap_or_default()
        .max(1);
    let (past, current): (Hsla, Hsla) = if cx.theme().is_dark() {
        (rgb(0x7498eb).into(), rgb(0xf066a4).into())
    } else {
        (rgb(0x3157ac).into(), rgb(0xd6538c).into())
    };
    let legend = |color: Hsla, key| {
        h_flex()
            .gap_1()
            .child(div().size(px(8.)).bg(color).rounded_full())
            .child(caption(tr(cx, key), cx))
    };
    let labels = h_flex()
        .gap_4()
        .child(legend(past, "home.previous"))
        .child(legend(current, "home.this"));
    let bar = |t: u64, color: Hsla| {
        div()
            .w(px(10.))
            .h(px(92.) * (t as f32 / peak as f32))
            .rounded_t(px(4.))
            .bg(color)
    };
    let mut chart = h_flex().w_full().justify_between();
    for (i, (day, &(a, b))) in weekdays(cx).zip(pairs).enumerate() {
        let tip = format!(
            "{day} · {} {} / {} {}",
            tr(cx, "home.previous"),
            duration(a),
            tr(cx, "home.this"),
            duration(b)
        );
        let bars = h_flex()
            .h(px(96.))
            .items_end()
            .gap(px(3.))
            .child(bar(a, past))
            .child(bar(b, current));
        chart = chart.child(
            v_flex()
                .id(("week-day", i))
                .items_center()
                .gap_1()
                .child(bars)
                .child(caption(day, cx))
                .tooltip(move |window, cx| quiet_tooltip(tip.clone(), window, cx)),
        );
    }
    v_flex().gap_2().child(labels).child(chart)
}
fn weekly_table(pairs: &[(u64, u64); 7], cx: &App) -> Div {
    let row = |label: &str, a: String, b: String, shaded: bool| {
        h_flex()
            .h(px(19.))
            .rounded(px(6.))
            .px_2()
            .when(shaded, |v| {
                v.bg(SurfaceLevels::current(cx).raised.opacity(0.48))
            })
            .text_size(px(13.))
            .line_height(px(18.))
            .child(
                div()
                    .flex_1()
                    .text_color(cx.theme().muted_foreground)
                    .child(label.to_owned()),
            )
            .child(div().flex_1().text_center().child(a))
            .child(
                div()
                    .flex_1()
                    .text_center()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(b),
            )
    };
    v_flex()
        .child(row(
            "",
            tr(cx, "home.previous").into(),
            tr(cx, "home.this").into(),
            false,
        ))
        .children(
            weekdays(cx)
                .zip(pairs)
                .enumerate()
                .map(|(i, (day, &(a, b)))| row(day, duration(a), duration(b), i % 2 == 0)),
        )
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/home/stats.rs"]
mod tests;
