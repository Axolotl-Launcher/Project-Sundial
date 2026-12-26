// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The information grid uses persisted ordering and widths, not mock dashboard data.
use super::{Geometry, RootView, info};
use crate::i18n::tr;
use axlauncher_core::desktop::settings::{HomePreferences, Widget, WidgetKind as Kind};
use axlauncher_ui::{
    ActiveTheme, Context, DesignIcon, Disableable, Div, FontWeight, IntoElement, Pixels, Window,
    div, h_flex, library, prelude::*, px, v_flex,
};
use jiff::{Timestamp, civil::Date, tz::TimeZone};

fn title(kind: Kind) -> &'static str {
    match kind {
        Kind::Calendar => "home.calendar",
        Kind::Insights => "home.insights",
        Kind::Challenge => "home.challenge",
        Kind::Instances => "home.pinned.title",
        Kind::Servers => "home.servers-pinned",
    }
}

impl RootView {
    pub(super) fn home_info(
        &self,
        g: Geometry,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let (section, width) = g.section(window);
        let today = TimeZone::system().to_datetime(Timestamp::now()).date();
        let prefs = self.home_preferences();
        let mut grid = h_flex().items_stretch().w_full().gap(px(20.)).flex_wrap();
        for (index, widget) in prefs.widgets.iter().enumerate() {
            let size = widget_width(width, *widget);
            let body = match widget.kind {
                Kind::Calendar => self.calendar(today, cx),
                Kind::Insights => self.insights(today, cx),
                Kind::Challenge => self.challenge(today, prefs.challenge, cx),
                Kind::Instances => self.pinned_instances(size, cx),
                Kind::Servers => self.server_card(cx),
            };
            let tools = self
                .home
                .widgets
                .editing
                .then(|| self.edit_tools(index, prefs.widgets.len(), cx));
            let frame = v_flex()
                .id(("home-widget", index))
                .w(size)
                .flex_shrink_0()
                .gap_2()
                .children(tools)
                .child(body.h(px(330.)).flex_shrink_0());
            grid = grid.child(frame);
        }
        if !self.home.widgets.editing && width >= px(1120.) {
            grid = grid.child(self.add_slot(width, cx));
        }
        let header = self.info_header(cx);
        section
            .gap_5()
            .child(header)
            .when(self.home.widgets.editing, |v| {
                v.child(self.widget_picker(&prefs, cx))
            })
            .child(grid)
    }
    fn add_slot(&self, width: Pixels, cx: &Context<'_, Self>) -> Div {
        let text = tr(cx, "home.add");
        let add = library::button("widget-slot", library::Tone::Plain, cx)
            .w_full()
            .h(px(330.))
            .rounded(px(18.))
            .border_1()
            .border_color(cx.theme().border)
            .accessibility_label(text)
            .disabled(self.settings_readonly())
            .child(
                v_flex()
                    .gap_3()
                    .items_center()
                    .child(axlauncher_ui::Icon::new(DesignIcon::Plus).size(px(20.)))
                    .child(text),
            )
            .on_click(cx.listener(|root, _, _, cx| {
                root.home.widgets.editing = true;
                cx.notify();
            }));
        div().w(((width - px(40.)) * 0.16).floor()).child(add)
    }
    fn info_header(&self, cx: &Context<'_, Self>) -> Div {
        let key = if self.home.widgets.editing {
            "home.done"
        } else {
            "home.customize"
        };
        h_flex()
            .gap_2()
            .justify_end()
            .flex_wrap()
            .when(!self.home.widgets.editing, |v| {
                v.child(self.edit_button("home.add", cx))
            })
            .child(self.edit_button(key, cx))
    }
    fn edit_button(&self, key: &'static str, cx: &Context<'_, Self>) -> axlauncher_ui::Button {
        let icon = if key == "home.add" {
            DesignIcon::Plus
        } else {
            DesignIcon::Settings
        };
        library::button(key, library::Tone::Subtle, cx)
            .rounded_full()
            .px_4()
            .icon(icon)
            .label(tr(cx, key))
            .disabled(self.settings_readonly())
            .on_click(cx.listener(|view, _, _, cx| {
                view.home.widgets.editing = !view.home.widgets.editing;
                cx.notify();
            }))
    }
    fn widget_picker(&self, prefs: &HomePreferences, cx: &Context<'_, Self>) -> Div {
        let mut row = h_flex().gap_2().flex_wrap();
        for kind in Kind::ALL {
            let enabled = !prefs.widgets.iter().any(|w| w.kind == kind);
            row = row.child(
                self.widget_button(title(kind), DesignIcon::Plus, Edit::Add(kind), cx)
                    .disabled(!enabled || self.home.widgets.saving)
                    .label(tr(cx, title(kind))),
            );
        }
        row.child(
            self.widget_button("home.reset", DesignIcon::RotateCcw, Edit::Reset, cx)
                .label(tr(cx, "home.reset")),
        )
    }
    fn edit_tools(&self, index: usize, len: usize, cx: &Context<'_, Self>) -> Div {
        let saving = self.home.widgets.saving;
        h_flex()
            .gap_1()
            .child(
                self.widget_button(
                    "home.left",
                    DesignIcon::ArrowLeft,
                    Edit::Move(index, -1),
                    cx,
                )
                .disabled(saving || index == 0),
            )
            .child(
                self.widget_button(
                    "home.right",
                    DesignIcon::ArrowRight,
                    Edit::Move(index, 1),
                    cx,
                )
                .disabled(saving || index + 1 == len),
            )
            .child(self.widget_button("home.resize", DesignIcon::Maximize, Edit::Resize(index), cx))
            .child(self.widget_button("home.remove", DesignIcon::Trash, Edit::Remove(index), cx))
    }
    fn widget_button(
        &self,
        key: &'static str,
        icon: DesignIcon,
        action: Edit,
        cx: &Context<'_, Self>,
    ) -> axlauncher_ui::Button {
        library::button(key, library::Tone::Normal, cx)
            .rounded_full()
            .when(
                matches!(action, Edit::Move(..) | Edit::Resize(_) | Edit::Remove(_)),
                |b| b.size(px(34.)).p_0().icon_size(px(16.)).content_gap(px(0.)),
            )
            .icon(icon)
            .accessibility_label(tr(cx, key))
            .tooltip(tr(cx, key))
            .disabled(self.home.widgets.saving)
            .on_click(cx.listener(move |root, _, window, cx| {
                let mut prefs = root.home_preferences();
                action.apply(&mut prefs.widgets);
                root.save_home(prefs, window, cx);
            }))
    }
    fn challenge(&self, today: Date, offset: usize, cx: &Context<'_, Self>) -> Div {
        let index = (today.day_of_year() as usize + offset % CHALLENGES.len()) % CHALLENGES.len();
        let (key, difficulty, hint) = CHALLENGES[index];
        let heading = info::card_heading(
            DesignIcon::Target,
            tr(cx, "home.challenge"),
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(format!("No. {}", index + 1))
                .into_any_element(),
            cx,
        );
        let swap = library::button("home-next-challenge", library::Tone::Plain, cx)
            .label(tr(cx, "home.swap"))
            .icon(DesignIcon::RefreshCw)
            .disabled(self.settings_readonly() || self.home.widgets.saving)
            .on_click(cx.listener(|root, _, window, cx| {
                let mut prefs = root.home_preferences();
                prefs.challenge = prefs.challenge.wrapping_add(1) % CHALLENGES.len();
                root.save_home(prefs, window, cx);
            }));
        info::card(cx)
            .child(heading)
            .child(
                v_flex()
                    .flex_1()
                    .gap_2()
                    .justify_center()
                    .child(difficulty_meter(difficulty, cx))
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(FontWeight::BOLD)
                            .child(tr(cx, key)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(tr(cx, hint)),
                    ),
            )
            .child(info::action_footer(swap, cx))
    }
}

const CHALLENGES: [(&str, &str, &str); 6] = [
    ("daily.bridge", "daily.easy", "daily.bridge-tip"),
    ("daily.cave", "daily.medium", "daily.cave-tip"),
    ("daily.garden", "daily.easy", "daily.garden-tip"),
    ("daily.rail", "daily.medium", "daily.rail-tip"),
    ("daily.village", "daily.hard", "daily.village-tip"),
    ("daily.ocean", "daily.medium", "daily.ocean-tip"),
];

fn difficulty_meter(key: &'static str, cx: &axlauncher_ui::App) -> Div {
    let (level, color) = match key {
        "daily.easy" => (1, cx.theme().success),
        "daily.medium" => (2, cx.theme().warning),
        _ => (3, cx.theme().danger),
    };
    let bars = h_flex().items_end().gap(px(2.)).children((0..3).map(|i| {
        div()
            .w(px(4.))
            .h(px(6. + i as f32 * 4.))
            .rounded(px(1.5))
            .bg(if i < level {
                color
            } else {
                cx.theme().foreground.opacity(0.18)
            })
    }));
    h_flex().gap_2().child(bars).child(
        div()
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(cx.theme().sidebar_foreground)
            .child(tr(cx, key)),
    )
}

fn widget_width(width: Pixels, widget: Widget) -> Pixels {
    if widget.wide || width < px(720.) {
        return width;
    }
    let tile = if width < px(1120.) {
        (width - px(20.)) / 2.
    } else {
        match widget.kind {
            Kind::Calendar => (width - px(40.)) * 0.39,
            Kind::Insights => (width - px(40.)) * 0.35,
            Kind::Challenge => (width - px(40.)) * 0.26,
            Kind::Instances => (width - px(40.)) * 0.51,
            Kind::Servers => (width - px(40.)) * 0.33,
        }
    };
    tile.floor()
}

#[derive(Clone, Copy)]
enum Edit {
    Add(Kind),
    Move(usize, isize),
    Remove(usize),
    Resize(usize),
    Reset,
}
impl Edit {
    fn apply(self, list: &mut Vec<Widget>) {
        match self {
            Self::Add(kind) if !list.iter().any(|w| w.kind == kind) => {
                list.push(Widget { kind, wide: false })
            }
            Self::Move(i, delta)
                if i < list.len() && i.saturating_add_signed(delta) < list.len() =>
            {
                list.swap(i, i.saturating_add_signed(delta))
            }
            Self::Remove(i) if i < list.len() => {
                list.remove(i);
            }
            Self::Resize(i) if i < list.len() => list[i].wide = !list[i].wide,
            Self::Reset => *list = HomePreferences::default().widgets,
            _ => (),
        }
    }
}
