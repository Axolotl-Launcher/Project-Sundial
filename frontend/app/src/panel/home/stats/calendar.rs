// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Calendar grid and selected-day instance details.

use super::{RootView, Stats, caption, duration, info, weekdays};
use crate::i18n::tr;
use axlauncher_ui::{
    ActiveTheme, App, Context, Div, FontWeight, Hsla, IntoElement, Pixels, Window, div, h_flex,
    library, prelude::*, px, quiet_tooltip, v_flex,
};
use jiff::{ToSpan, civil::Date};

pub(super) fn calendar_grid(
    stats: &Stats,
    selected: Date,
    today: Date,
    cx: &Context<'_, RootView>,
) -> Div {
    let month = selected.first_of_month();
    let offset = month.weekday().to_monday_zero_offset();
    let weeks = (offset + month.days_in_month() + 6) / 7;
    let height = px(152. / f32::from(weeks) - 3.);
    let mut grid = v_flex().min_w_0().h(px(170.)).gap(px(3.));
    grid = grid.child(h_flex().gap(px(3.)).children(weekdays(cx).map(|w| {
        caption(w, cx)
            .flex_1()
            .min_w_0()
            .line_height(px(18.))
            .text_center()
    })));
    for week in 0..weeks {
        let first = week * 7 - offset;
        let cells =
            (first..first + 7).map(|idx| calendar_cell(stats, selected, today, idx, height, cx));
        grid = grid.child(h_flex().gap(px(3.)).children(cells));
    }
    grid
}
fn calendar_cell(
    stats: &Stats,
    selected: Date,
    today: Date,
    index: i8,
    height: Pixels,
    cx: &Context<'_, RootView>,
) -> axlauncher_ui::AnyElement {
    let month = selected.first_of_month();
    if index < 0 || index >= month.days_in_month() {
        return div()
            .flex_1()
            .min_w_0()
            .h(height)
            .border_2()
            .border_color(cx.theme().transparent)
            .into_any_element();
    }
    let date = month.saturating_add(index.days());
    let seconds = stats.at(date);
    let level = match seconds {
        0 => 0,
        1..=899 => 1,
        900..=3599 => 2,
        3600..=7199 => 3,
        _ => 4,
    };
    let active = date == selected;
    let fill = heat_color(level, cx);
    let tip = format!("{date} · {}", duration(seconds));
    h_flex()
        .id(("play-day", index as usize))
        .debug_selector(move || format!("home-calendar-day-{}", date.day()))
        .cursor_pointer()
        .on_click(cx.listener(move |root, _, _, cx| {
            root.select_calendar_day(date);
            cx.notify();
        }))
        .flex_1()
        .min_w_0()
        .h(height)
        .items_center()
        .justify_center()
        .rounded(px(5.))
        .bg(fill)
        .border_2()
        .border_color(if active {
            cx.theme().primary
        } else {
            cx.theme().transparent
        })
        .when(!active, |v| {
            v.hover(|s| s.border_color(cx.theme().sidebar_foreground))
        })
        .when(date > today && !active, |c| c.opacity(0.55))
        .when(level >= 3, |c| c.text_color(cx.theme().primary_foreground))
        .child(
            div()
                .w_full()
                .text_center()
                .text_size(px(12.))
                .line_height(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(date.day().to_string()),
        )
        .tooltip(move |window, cx| quiet_tooltip(tip.clone(), window, cx))
        .into_any_element()
}

fn heat_color(level: usize, cx: &App) -> Hsla {
    if level == 0 {
        cx.theme().foreground.opacity(0.08)
    } else {
        cx.theme()
            .primary
            .opacity([0., 0.22, 0.40, 0.72, 0.92][level])
    }
}

impl RootView {
    pub(super) fn day_details(&self, date: Date, seconds: u64, cx: &Context<'_, RootView>) -> Div {
        let heading = h_flex()
            .h(px(21.))
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(date.strftime(tr(cx, "home.day-instances")).to_string()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(crate::i18n::interpolate(
                        tr(cx, "home.day-minutes"),
                        &[("minutes", &seconds.div_ceil(60).to_string())],
                    )),
            )
            .child(div().flex_1())
            .child(
                h_flex()
                    .gap(px(3.))
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(cx, "home.less"))
                    .children((0..5).map(|level| {
                        div()
                            .size(px(10.))
                            .rounded(px(3.))
                            .bg(heat_color(level, cx))
                    }))
                    .child(tr(cx, "home.more-play")),
            );
        info::footer(cx)
            .mx(px(-14.))
            .mb(px(-14.))
            .px(px(14.))
            .mt_auto()
            .gap(px(2.))
            .child(heading)
            .child(self.daily_instances(date, cx))
    }

    fn daily_instances(&self, date: Date, cx: &Context<'_, RootView>) -> Div {
        let entries = self.home.stats.played_on(date, self.instances.entries());
        let Some(&(instance, seconds)) = entries.first() else {
            return h_flex()
                .h(px(34.))
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .debug_selector(|| "calendar-no-play".into())
                .child(tr(cx, "home.no-play-day"));
        };
        let action = self
            .library_play(instance, false, cx)
            .min_w(px(28.))
            .size(px(28.))
            .px_0()
            .content_gap(px(0.))
            .label("");
        let row = self.day_row(instance, seconds, cx).child(action);
        if entries.len() == 1 {
            return row;
        }
        row.child(
            library::button("calendar-browse-day", library::Tone::Plain, cx)
                .debug_selector(|| "calendar-browse-day".into())
                .h(px(28.))
                .px_2()
                .text_sm()
                .label(tr(cx, "home.browse-day"))
                .on_click(cx.listener(move |_, _, window, cx| open_day(date, window, cx))),
        )
    }

    fn day_row(
        &self,
        instance: &axlauncher_core::desktop::instance_model::Instance,
        seconds: u64,
        cx: &axlauncher_ui::App,
    ) -> Div {
        h_flex()
            .h(px(34.))
            .gap_2()
            .flex_shrink_0()
            .child(self.calendar_icon(instance, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(instance.name().to_owned()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(duration(seconds)),
            )
    }
}

fn open_day(date: Date, window: &mut Window, cx: &mut Context<'_, RootView>) {
    use axlauncher_ui::ScrollableElement;
    let view = cx.entity();
    axlauncher_ui::open_quiet_dialog(window, cx, move |dialog, window, cx| {
        let root = view.read(cx);
        let entries = root.home.stats.played_on(date, root.instances.entries());
        let rows = v_flex()
            .gap_2()
            .debug_selector(|| "calendar-day-rows".into())
            .children(
                entries
                    .into_iter()
                    .map(|(instance, seconds)| root.day_row(instance, seconds, cx)),
            );
        dialog
            .title(format!("{date} · {}", tr(cx, "home.calendar")))
            .width(px(480.).min(window.viewport_size().width - px(48.)))
            .child(
                v_flex()
                    .id("calendar-all-instances")
                    .max_h(window.viewport_size().height * 0.6)
                    .overflow_y_scrollbar()
                    .child(rows),
            )
    });
}

#[cfg(all(test, debug_assertions))]
#[path = "../../../../../../tests/frontend/app/src/panel/home/stats/calendar.rs"]
pub(in crate::panel::home) mod tests;
