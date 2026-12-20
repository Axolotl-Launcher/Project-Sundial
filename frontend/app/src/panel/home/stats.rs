// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Split sessions at local midnight before deriving calendar and weekly totals.
use super::{RootView, info};
use crate::i18n::tr;
use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_ui::{
    ActiveTheme, App, Context, DesignIcon, Disableable, Div, FontWeight, Hsla, IntoElement, Pixels,
    SurfaceLevels, div, h_flex, library, prelude::*, px, quiet_tooltip, rgb, v_flex,
};
use jiff::{Timestamp, ToSpan, civil::Date, tz::TimeZone};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Stats {
    days: BTreeMap<Date, u64>,
    instances: Vec<(String, BTreeMap<Date, u64>)>,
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
        for (&date, &secs) in &days {
            *self.days.entry(date).or_default() += secs;
        }
        self.instances.push((instance.name().to_owned(), days));
    }
    fn favorite(&self, monday: Date, today: Date) -> Option<&str> {
        self.instances
            .iter()
            .map(|(name, days)| {
                (
                    name.as_str(),
                    days.range(monday..=today).map(|(_, v)| v).sum::<u64>(),
                )
            })
            .filter(|(_, v)| *v > 0)
            .max_by_key(|(_, v)| *v)
            .map(|(name, _)| name)
    }
    fn at(&self, date: Date) -> u64 {
        self.days.get(&date).copied().unwrap_or_default()
    }
}

fn split(days: &mut BTreeMap<Date, u64>, zone: &TimeZone, start: u64, seconds: u64) {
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
        *days.entry(date).or_default() += until - cursor;
        cursor = until;
    }
}
fn duration(t: u64) -> String {
    if t < 60 {
        format!("{t}s")
    } else if t < 3600 {
        format!("{}m", t / 60)
    } else {
        format!("{}h {:02}m", t / 3600, t / 60 % 60)
    }
}
fn caption(text: impl Into<axlauncher_ui::SharedString>, cx: &App) -> Div {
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
fn weekdays(cx: &App) -> impl Iterator<Item = &'static str> {
    tr(cx, "home.weekdays").split_whitespace()
}

impl RootView {
    pub(super) fn calendar(&self, today: Date, width: Pixels, cx: &Context<'_, Self>) -> Div {
        let month = self.home.widgets.month.unwrap_or(today).first_of_month();
        let controls = h_flex()
            .gap_1()
            .child(caption(
                month.strftime(tr(cx, "home.month")).to_string(),
                cx,
            ))
            .child(Self::month_button(month, -1, cx))
            .child(Self::month_button(month, 1, cx).disabled(month >= today.first_of_month()));
        let heading = info::card_heading(
            DesignIcon::Calendar,
            tr(cx, "home.calendar"),
            controls.into_any_element(),
            cx,
        );
        self.home.stats.calendar(heading, month, today, width, cx)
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
        let (id, icon) = if step < 0 {
            ("home.prev-month", DesignIcon::ChevronLeft)
        } else {
            ("home.next-month", DesignIcon::ChevronRight)
        };
        library::icon_button(id, icon, tr(cx, id), cx)
            .size(px(24.))
            .px_0()
            .on_click(cx.listener(move |root, _, _, cx| {
                root.home.widgets.month = Some(month.saturating_add(step.months()));
                cx.notify();
            }))
    }
}

impl Stats {
    fn calendar(&self, heading: Div, month: Date, today: Date, width: Pixels, cx: &App) -> Div {
        let played = self.days.range(month..=month.last_of_month());
        let best = played.clone().max_by_key(|(_, secs)| *secs);
        let total = played.clone().map(|(_, v)| v).sum();
        let count = played.count();
        let longest = best.map_or_else(
            || "—".into(),
            |(d, v)| format!("{} · {}", d.day(), duration(*v)),
        );
        let facts = v_flex()
            .gap_1()
            .child(figure(duration(total)))
            .child(caption(tr(cx, "home.month-time"), cx))
            .child(figure(count.to_string()))
            .child(caption(tr(cx, "home.days"), cx))
            .child(figure(longest))
            .child(caption(tr(cx, "home.best"), cx));
        let cell = ((width - px(192.)) / 7.).clamp(px(20.), px(31.)).floor();
        let grid = calendar_grid(self, month, today, cell, cx);
        info::card(cx).child(heading).child(
            h_flex()
                .items_start()
                .gap_4()
                .flex_wrap()
                .child(grid)
                .child(facts),
        )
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
            .child(heading)
            .child(overview)
            .child(chart)
            .child(caption(footer, cx).truncate())
    }
}

fn calendar_grid(stats: &Stats, month: Date, today: Date, size: Pixels, cx: &App) -> Div {
    let offset = month.weekday().to_monday_zero_offset();
    let mut grid = v_flex().gap_1();
    grid = grid.child(
        h_flex()
            .gap_1()
            .children(weekdays(cx).map(|w| caption(w, cx).w(size).text_center())),
    );
    for week in 0..6 {
        let first = week * 7 - offset;
        if first >= month.days_in_month() {
            break;
        }
        let cells = (first..first + 7).map(|idx| calendar_cell(stats, month, today, idx, size, cx));
        grid = grid.child(h_flex().gap_1().children(cells));
    }
    grid
}
fn calendar_cell(
    stats: &Stats,
    month: Date,
    today: Date,
    index: i8,
    size: Pixels,
    cx: &App,
) -> axlauncher_ui::AnyElement {
    if index < 0 || index >= month.days_in_month() {
        return div().size(size).into_any_element();
    }
    let date = month.saturating_add(index.days());
    let seconds = stats.at(date);
    let opacity = match seconds {
        0 => 0.,
        1..=899 => 0.22,
        900..=3599 => 0.4,
        3600..=7199 => 0.62,
        _ => 0.92,
    };
    let fill = if seconds == 0 {
        SurfaceLevels::current(cx).raised
    } else {
        cx.theme().primary.opacity(opacity)
    };
    let tip = format!("{date} · {}", duration(seconds));
    h_flex()
        .id(("play-day", index as usize))
        .size(size)
        .justify_center()
        .text_xs()
        .rounded(px(7.))
        .bg(fill)
        .when(date == today, |c| {
            c.border_2().border_color(cx.theme().foreground)
        })
        .when(date > today, |c| c.opacity(0.42))
        .when(opacity > 0.6, |c| {
            c.text_color(cx.theme().primary_foreground)
        })
        .child(date.day().to_string())
        .tooltip(move |window, cx| quiet_tooltip(tip.clone(), window, cx))
        .into_any_element()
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
    let row = |label: &str, a: String, b: String| {
        h_flex()
            .text_sm()
            .child(div().flex_1().child(label.to_owned()))
            .child(div().flex_1().child(a))
            .child(div().flex_1().child(b))
    };
    v_flex()
        .child(row(
            "",
            tr(cx, "home.previous").into(),
            tr(cx, "home.this").into(),
        ))
        .children(
            weekdays(cx)
                .zip(pairs)
                .map(|(day, &(a, b))| row(day, duration(a), duration(b))),
        )
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/home/stats.rs"]
mod tests;
