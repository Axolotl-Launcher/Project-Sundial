// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Recently played instances and the wording of how long ago they were played.

use std::time::{SystemTime, UNIX_EPOCH};

use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Context, Div, ElementId, FontWeight, SurfaceLevels, TagKind, Window, div,
    h_flex, px, tag, v_flex,
};

use crate::i18n::{interpolate, tr};
use crate::panel::instances::{loader_kind, loader_label};

use super::RootView;

/// Rows the first section lists before sending the reader to the library.
pub(super) const RECENT_LIMIT: usize = 5;
const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

/// How long ago something happened, in the largest unit that fits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ago {
    Never,
    JustNow,
    Minutes(u64),
    Hours(u64),
    Yesterday,
    Days(u64),
}

impl Ago {
    pub(super) fn since(last: Option<u64>, now: u64) -> Self {
        let Some(last) = last else {
            return Self::Never;
        };
        let elapsed = now.saturating_sub(last);
        match elapsed {
            0..MINUTE => Self::JustNow,
            MINUTE..HOUR => Self::Minutes(elapsed / MINUTE),
            HOUR..DAY => Self::Hours(elapsed / HOUR),
            _ if elapsed < 2 * DAY => Self::Yesterday,
            _ => Self::Days(elapsed / DAY),
        }
    }

    pub(super) fn text(self, cx: &App) -> String {
        let counted = |key, count: u64| interpolate(tr(cx, key), &[("count", &count.to_string())]);
        match self {
            Self::Never => tr(cx, "library.never").to_owned(),
            Self::JustNow => tr(cx, "home.ago.now").to_owned(),
            Self::Minutes(count) => counted("home.ago.minutes", count),
            Self::Hours(count) => counted("home.ago.hours", count),
            Self::Yesterday => tr(cx, "library.yesterday").to_owned(),
            Self::Days(days) => interpolate(tr(cx, "library.days"), &[("days", &days.to_string())]),
        }
    }
}

impl Ago {
    /// The same span as a large figure and the unit that follows it.
    pub(super) fn figure(self, cx: &App) -> (String, &'static str) {
        match self {
            Self::Never => ("—".to_owned(), ""),
            Self::JustNow => ("0".to_owned(), tr(cx, "home.ago.unit.minutes")),
            Self::Minutes(count) => (count.to_string(), tr(cx, "home.ago.unit.minutes")),
            Self::Hours(count) => (count.to_string(), tr(cx, "home.ago.unit.hours")),
            Self::Yesterday => ("1".to_owned(), tr(cx, "home.ago.unit.days")),
            Self::Days(count) => (count.to_string(), tr(cx, "home.ago.unit.days")),
        }
    }
}

pub(super) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// The loader and game version on one line, such as `Fabric 1.21.1`.
pub(super) fn version_text(instance: &Instance, cx: &App) -> String {
    let kind = loader_kind(instance);
    let loader = if kind == "vanilla" {
        "Minecraft".into()
    } else {
        loader_label(kind)
    };
    let version = instance
        .game()
        .and_then(|game| game.base().map(str::to_owned))
        .unwrap_or_else(|| tr(cx, "instances.no-version").to_owned());
    format!("{loader} {version}")
}

impl RootView {
    pub(super) fn home_recent_row(
        &self,
        instance: &Instance,
        time: u64,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> axlauncher_ui::Stateful<Div> {
        let directory = instance.location().directory().to_owned();
        let group: axlauncher_ui::SharedString =
            format!("home-recent:{}", directory.display()).into();
        let selected = self.instances.is_selected(&directory);
        let raised = SurfaceLevels::current(cx).raised.opacity(0.72);
        let play = self.library_play(instance, false, cx);
        let identity = row_identity(instance, cx);
        let ago = Ago::since(instance.play_history().1, time).text(cx);
        let chosen = directory;
        h_flex()
            .id(ElementId::Name(group.clone()))
            .group(group.clone())
            .h(px(70.))
            .px_3()
            .gap_4()
            .rounded(px(16.))
            .cursor_pointer()
            .when(selected, |row| row.bg(raised))
            .hover(move |style| style.bg(raised))
            .on_click(cx.listener(move |view, _, _, cx| view.select_instance(chosen.clone(), cx)))
            .child(
                self.instance_icon(instance, false, window, cx)
                    .size(px(48.)),
            )
            .child(identity)
            .child(
                div()
                    .flex_shrink_0()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(ago),
            )
            .child(
                div()
                    .invisible()
                    .group_hover(group, |style| style.visible())
                    .child(play),
            )
    }
}

/// The instance's name with its kind tag, above its loader and version.
fn row_identity(instance: &Instance, cx: &App) -> Div {
    let kind = tag(
        "home-recent-kind",
        TagKind::Neutral,
        tr(cx, "home.recent.instance"),
        cx,
    );
    let name = div()
        .min_w_0()
        .truncate()
        .font_weight(FontWeight::BOLD)
        .child(instance.name().to_owned());
    v_flex()
        .min_w_0()
        .flex_1()
        .child(h_flex().gap_2().child(name).child(kind))
        .child(
            div()
                .truncate()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(version_text(instance, cx)),
        )
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/home/recent.rs"]
mod tests;

pub(super) fn stat(value: String, unit: &'static str, caption: &'static str, cx: &App) -> Div {
    v_flex()
        .child(
            h_flex()
                .items_end()
                .gap_1()
                .child(
                    div()
                        .text_size(px(36.))
                        .line_height(px(42.))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .child(value),
                )
                .child(
                    div()
                        .pb_1()
                        .text_size(px(18.))
                        .font_weight(FontWeight::BOLD)
                        .child(unit),
                ),
        )
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(caption),
        )
}
