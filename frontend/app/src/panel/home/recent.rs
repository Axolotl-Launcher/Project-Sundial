// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Recently played instances and the wording of how long ago they were played.

use std::time::{SystemTime, UNIX_EPOCH};

use axlauncher_core::desktop::{
    instance_model::Instance,
    launching::quick::{Destination, World},
    settings::Server,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DesignIcon, Div, ElementId, FontWeight, Icon,
    IntoElement, SurfaceLevels, TagKind, div, h_flex, img, px, tag, v_flex,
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

pub(super) fn elapsed(last: Option<u64>, time: u64, cx: &App) -> String {
    Ago::since(last, time).text(cx)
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
        cx: &mut Context<'_, Self>,
    ) -> axlauncher_ui::Stateful<Div> {
        let directory = instance.location().directory().to_owned();
        let group: axlauncher_ui::SharedString =
            format!("home-recent:{}", directory.display()).into();
        let selected = self.instances.is_selected(&directory);
        let raised = SurfaceLevels::current(cx).raised.opacity(0.72);
        let play = self.library_play(instance, false, cx);
        let identity = row_identity(instance, cx);
        let ago = elapsed(instance.play_history().1, time, cx);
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
            .child(self.instance_icon(instance, false, cx).size(px(48.)))
            .child(identity)
            .child(
                div()
                    .flex_shrink_0()
                    .text_sm()
                    .text_color(cx.theme().foreground)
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
                .text_color(cx.theme().sidebar_foreground)
                .child(version_text(instance, cx)),
        )
}

pub(super) fn play_stats(instance: &Instance, cx: &App) -> Div {
    let (seconds, last) = instance.play_history();
    let (ago, unit) = Ago::since(last, now()).figure(cx);
    h_flex()
        .gap_10()
        .pl_8()
        .border_l_1()
        .border_color(cx.theme().border)
        .child(stat(
            (seconds / 3600).to_string(),
            "h",
            tr(cx, "home.stat.played"),
            cx,
        ))
        .child(stat(
            instance.play_sessions().to_string(),
            "",
            tr(cx, "home.stat.launches"),
            cx,
        ))
        .child(stat(ago, unit, tr(cx, "home.stat.last"), cx))
}

fn stat(value: String, unit: &'static str, caption: &'static str, cx: &App) -> Div {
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

pub(super) enum QuickTarget<'a> {
    World(&'a World),
    Server(&'a Server, Option<u64>, String),
}

impl QuickTarget<'_> {
    pub(super) fn row(
        self,
        owner: &Instance,
        hint: Option<String>,
        time: u64,
        cx: &App,
        button: impl FnOnce(Destination, bool) -> AnyElement,
    ) -> AnyElement {
        let (name, detail, kind, art, destination, busy, last) = match self {
            Self::World(w) => (
                &w.name,
                mode(w, cx),
                "home.world",
                world_icon(w),
                Destination::world(&w.folder),
                w.busy,
                w.last,
            ),
            Self::Server(s, last, detail) => (
                &s.name,
                detail,
                "home.server",
                Icon::new(DesignIcon::Server)
                    .size(px(22.))
                    .into_any_element(),
                Destination::server(&s.address),
                false,
                last,
            ),
        };
        let Some(target) = destination else {
            return div().child(name.clone()).into_any_element();
        };
        let id = format!(
            "recent-{}-{:?}",
            owner.location().directory().display(),
            target.arguments()
        );
        let detail = match hint {
            Some(hint) => format!("{hint}  ·  {detail}"),
            None => detail,
        };
        let play = button(target, busy);
        let identity = identity(name, kind, detail, cx);
        let last = last.map(|last| elapsed(Some(last), time, cx));
        quick_row(id, art, identity, last, play, cx)
    }
}

fn quick_row(
    id: String,
    art: AnyElement,
    identity: Div,
    last: Option<String>,
    play: AnyElement,
    cx: &App,
) -> AnyElement {
    let group: axlauncher_ui::SharedString = id.into();
    h_flex()
        .id(axlauncher_ui::ElementId::Name(group.clone()))
        .group(group.clone())
        .gap_4()
        .px_3()
        .h(px(70.))
        .flex_shrink_0()
        .rounded(px(16.))
        .hover(|s| s.bg(SurfaceLevels::current(cx).raised.opacity(0.8)))
        .child(
            h_flex()
                .size(px(48.))
                .justify_center()
                .bg(SurfaceLevels::current(cx).card)
                .rounded(px(10.))
                .overflow_hidden()
                .child(art),
        )
        .child(identity)
        .children(last.map(|text| div().text_sm().child(text)))
        .child(
            div()
                .invisible()
                .group_hover(group, |s| s.visible())
                .child(play),
        )
        .into_any_element()
}

fn world_icon(world: &World) -> AnyElement {
    match &world.icon {
        Some(path) => img(path.clone()).size_full().into_any_element(),
        None => Icon::new(DesignIcon::Globe)
            .size(px(22.))
            .into_any_element(),
    }
}

fn mode(world: &World, cx: &App) -> String {
    let key = match world.mode {
        _ if world.hardcore => "home.hardcore",
        Some(0) => "home.survival",
        Some(1) => "home.creative",
        Some(2) => "home.adventure",
        Some(3) => "home.spectator",
        _ => "home.world",
    };
    let mut text = tr(cx, key).to_owned();
    if let Some(day) = world.day {
        text.push_str("  ·  ");
        text.push_str(&interpolate(
            tr(cx, "home.day"),
            &[("day", &day.to_string())],
        ));
    }
    text
}

fn identity(name: &str, kind: &'static str, detail: String, cx: &App) -> Div {
    let title = h_flex()
        .gap_2()
        .child(
            div()
                .truncate()
                .min_w_0()
                .font_weight(FontWeight::BOLD)
                .child(name.to_owned()),
        )
        .child(tag("kind", TagKind::Neutral, tr(cx, kind), cx));
    v_flex().flex_1().min_w_0().child(title).child(
        div()
            .truncate()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(detail),
    )
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/home/recent.rs"]
mod tests;
