// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Switching projects drops the previous card and its request.

use super::section;
use crate::i18n::{ago, interpolate, tr};
use axlauncher_core::desktop::{
    DesktopRuntime,
    content_catalog::{
        ModgradeError as Error, ModgradeProject as Key, ModgradeReport as Report,
        ModgradeStatus as Status, ProjectSummary, Provider, modgrade_report,
    },
};
use axlauncher_ui::{
    ActiveTheme, App, AppContext, Context, DesignIcon, Div, Entity, Icon, IntoElement, Render,
    Task, Window, div, h_flex, kit::base::Link, prelude::*, secondary_button, skeleton_block,
    skeleton_group, skeleton_line,
};

pub(in crate::discover) struct Safety {
    key: Key,
    runtime: DesktopRuntime,
    result: Option<Result<Option<Report>, Error>>,
    request: Option<Task<()>>,
}

impl Safety {
    pub(in crate::discover) fn load(
        project: &ProjectSummary,
        runtime: DesktopRuntime,
        cx: &mut App,
    ) -> Option<Entity<Self>> {
        let key = match project.source {
            Provider::Modrinth => Key::modrinth(&project.id),
            Provider::CurseForge => Key::curseforge(&project.id),
            Provider::BbsMc => None,
        }?;
        let state = cx.new(|cx| {
            let mut state = Self {
                key,
                runtime,
                result: None,
                request: None,
            };
            state.start(cx);
            state
        });
        Some(state)
    }

    fn start(&mut self, cx: &mut Context<'_, Self>) {
        let key = self.key.clone();
        let runtime = self.runtime.clone();
        self.result = None;
        self.request = Some(super::request(
            cx,
            move || modgrade_report(&runtime, key),
            |card, result| {
                card.result = Some(result);
                card.request = None;
            },
        ));
        cx.notify();
    }

    pub(in crate::discover) fn elevated(&self) -> bool {
        matches!(&self.result, Some(Ok(Some(report))) if elevated(report.status))
    }
}

fn elevated(status: Status) -> bool {
    !matches!(status, Status::Passed | Status::NotChecked)
}

impl Render for Safety {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let block = section("modgrade.title", cx).debug_selector(|| "modgrade".into());
        let label = match &self.result {
            Some(Ok(Some(report))) => return render_report(block, report, cx),
            Some(Ok(None)) => "modgrade.missing",
            Some(Err(Error::Throttled)) => "modgrade.limited",
            Some(Err(_)) => "modgrade.error",
            None => return block.gap_2().child(report_placeholder(cx)),
        };
        block
            .child(
                row(DesignIcon::Shield, tr(cx, label).into())
                    .text_color(cx.theme().muted_foreground),
            )
            .when(matches!(self.result, Some(Err(_))), |block| {
                block.items_start().child(
                    secondary_button("modgrade-retry", false, cx)
                        .label(tr(cx, "discover.retry"))
                        .on_click(cx.listener(|this, _, _, cx| this.start(cx))),
                )
            })
    }
}

fn report_placeholder(cx: &App) -> impl IntoElement + use<> {
    let line = |id: &'static str, width| {
        h_flex()
            .id(id)
            .gap_2()
            .h_5()
            .child(skeleton_block(cx).size_4())
            .child(skeleton_line("text", width, cx))
    };
    skeleton_group("modgrade-loading", tr(cx, "modgrade.pending"))
        .gap_2()
        .child(line("status", 0.46))
        .child(line("coverage", 0.78))
        .child(line("checked", 0.63))
        .child(
            h_flex()
                .id("source")
                .gap_2()
                .h_5()
                .child(skeleton_line("text", 0.57, cx))
                .child(skeleton_block(cx).size_3()),
        )
}

fn row(icon: DesignIcon, label: String) -> Div {
    h_flex()
        .gap_2()
        .items_start()
        .child(Icon::new(icon).mt_0p5().size_4().flex_shrink_0())
        .child(div().flex_1().min_w_0().whitespace_normal().child(label))
}

fn status_line(status: Status, cx: &App) -> Div {
    let theme = cx.theme();
    let (icon, color, key) = match status {
        Status::Passed => (DesignIcon::ShieldCheck, theme.success, "modgrade.passed"),
        Status::Warning => (DesignIcon::ShieldAlert, theme.warning, "modgrade.warning"),
        Status::Malware => (DesignIcon::ShieldAlert, theme.danger, "modgrade.malware"),
        Status::Unconfirmed => (
            DesignIcon::ShieldAlert,
            theme.warning,
            "modgrade.unconfirmed",
        ),
        Status::OtherPlatform => (DesignIcon::ShieldAlert, theme.warning, "modgrade.other"),
        Status::NotChecked => (
            DesignIcon::Shield,
            theme.muted_foreground,
            "modgrade.unchecked",
        ),
    };
    row(icon, tr(cx, key).into()).text_color(color)
}

fn checked_at(time: &str, now: u64, cx: &App) -> Option<String> {
    let time = time.parse::<jiff::Timestamp>().ok()?.as_second();
    let text = ago::elapsed(Some(u64::try_from(time).ok()?), now, cx);
    Some(interpolate(tr(cx, "modgrade.checked"), &[("ago", &text)]))
}

fn render_report(block: Div, report: &Report, cx: &App) -> Div {
    let coverage = report.coverage.map(|(checked, total)| {
        row(
            DesignIcon::Files,
            interpolate(
                tr(cx, "modgrade.coverage"),
                &[
                    ("checked", &checked.to_string()),
                    ("total", &total.to_string()),
                ],
            ),
        )
    });
    let time = report
        .checked_at
        .as_deref()
        .and_then(|s| checked_at(s, ago::now(), cx));
    let label = tr(cx, "modgrade.link");
    let link = Link::new("modgrade-source")
        .href(report.page().to_owned())
        .accessibility_label(label)
        .open_with(|url, _, _, cx| cx.open_url(url))
        .flex()
        .items_center()
        .gap_2()
        .text_color(cx.theme().link)
        .cursor_pointer()
        .child(label)
        .child(Icon::new(DesignIcon::ExternalLink).size_3());
    block
        .gap_2()
        .child(status_line(report.status, cx))
        .children(coverage)
        .children(time.map(|label| row(DesignIcon::Clock, label)))
        .child(link)
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/discover/sidebar/safety.rs"]
mod tests;
