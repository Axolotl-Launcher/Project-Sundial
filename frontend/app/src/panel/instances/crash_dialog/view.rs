// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Guide, actions, logs::Reader, steps, terminal_title_key};
use crate::i18n::{interpolate, tr};
use axlauncher_core::desktop::diagnostics::{Finding, RunReport};
use axlauncher_core::desktop::launching::GameTermination;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, DesignIcon, Div, ElementId, Entity, FontWeight, Icon, Label, QuietTabs,
    ScrollableElement, Window, div, h_flex, open_quiet_dialog, px, v_flex,
};
use std::{cell::Cell, rc::Rc};

pub(super) fn open(guide: Guide, window: &mut Window, cx: &mut App) {
    let reader = guide
        .report
        .clone()
        .map(|report| cx.new(|cx| Reader::new(report, window, cx)));
    show(guide, reader, window, cx);
}

pub(super) fn show(
    guide: Guide,
    reader: Option<Entity<Reader>>,
    window: &mut Window,
    cx: &mut App,
) {
    let tab = Rc::new(Cell::new(0));
    open_quiet_dialog(window, cx, move |dialog, window, cx| {
        let size = window.viewport_size();
        let wide = size.width >= px(852.);
        let width = if wide { px(918.) } else { px(480.) }.min(size.width - px(32.));
        let height = if reader.is_some() { px(422.) } else { px(252.) };
        let top = if wide { px(160.) } else { px(268.) };
        let height = (size.height - top).max(px(168.)).min(height);
        let body = v_flex()
            .w_full()
            .min_w_0()
            .gap_3()
            .child(heading(&guide, cx));
        let body = if wide {
            let right = v_flex()
                .w(px(334.))
                .h_full()
                .flex_shrink_0()
                .pl_5()
                .border_l_1()
                .border_color(cx.theme().border)
                .gap_4()
                .child(checklist(&guide, window, cx))
                .child(actions::buttons(&guide, window, cx));
            body.child(
                h_flex()
                    .w_full()
                    .h(height)
                    .gap_5()
                    .items_stretch()
                    .debug_selector(|| "crash-split".into())
                    .child(diagnosis(&guide, reader.clone(), cx))
                    .child(right),
            )
        } else {
            body.child(pages(&guide, reader.clone(), &tab, height, window, cx))
        };
        dialog.width(width).on_ok(|_, _, _| false).child(body)
    });
}

fn pages(
    guide: &Guide,
    reader: Option<Entity<Reader>>,
    tab: &Rc<Cell<usize>>,
    height: axlauncher_ui::Pixels,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let selected = tab.clone();
    let tabs = QuietTabs::segmented("crash-tabs")
        .tab(None, tr(cx, "crash.diagnosis"))
        .tab(None, tr(cx, "crash.guide"))
        .selected_index(tab.get())
        .on_change(move |index, window, _| {
            selected.set(*index);
            window.refresh();
        });
    let page = v_flex()
        .h(height)
        .min_w_0()
        .debug_selector(|| "crash-tab-body".into());
    let page = if tab.get() == 0 {
        page.child(diagnosis(guide, reader, cx))
    } else {
        page.child(checklist(guide, window, cx))
    };
    v_flex()
        .gap_3()
        .child(tabs)
        .child(page)
        .child(actions::buttons(guide, window, cx))
}

fn diagnosis(guide: &Guide, reader: Option<Entity<Reader>>, cx: &App) -> Div {
    let column = v_flex()
        .min_w_0()
        .flex_1()
        .h_full()
        .gap_2()
        .debug_selector(|| "crash-diagnosis".into());
    if let Some(reader) = reader {
        column
            .child(v_flex().h(px(120.)).min_h_0().child(advice(guide, cx)))
            .child(div().flex_1().min_h(px(90.)).w_full().child(reader))
    } else {
        column.child(advice(guide, cx))
    }
}

fn heading(guide: &Guide, cx: &App) -> Div {
    let title = tr(
        cx,
        if guide.attempt.startup() {
            "crash.start-title"
        } else {
            "crash.game-title"
        },
    );
    let name = guide.label.clone();
    v_flex()
        .gap_1()
        .flex_shrink_0()
        .min_w_0()
        .pr_8()
        .child(
            h_flex()
                .gap_2()
                .child(
                    Icon::new(DesignIcon::CircleAlert)
                        .size(px(22.))
                        .text_color(cx.theme().danger),
                )
                .child(Label::new(title).text_xl().font_weight(FontWeight::BOLD)),
        )
        .child(
            div()
                .id("crash-instance")
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .truncate()
                .child(name.clone())
                .tooltip(move |window, cx| axlauncher_ui::quiet_tooltip(name.clone(), window, cx)),
        )
}

fn advice(guide: &Guide, cx: &App) -> impl IntoElement + use<> {
    let mut body = v_flex().min_w_0().min_h_0().flex_1().gap_3().pr_2();
    if let Some(report) = &guide.report {
        body = body.child(findings(report, cx)).child(
            Label::new(terminal_title(report.termination(), cx))
                .text_sm()
                .text_color(cx.theme().muted_foreground),
        );
    } else {
        body = body.child(Label::new(guide.reason.clone())).child(
            Label::new(tr(cx, "crash.no-report"))
                .text_sm()
                .text_color(cx.theme().muted_foreground),
        );
    }
    scroll_panel("crash-advice", body)
}

fn checklist(guide: &Guide, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    scroll_panel("crash-checklist", steps::checklist(guide, window, cx))
}

fn scroll_panel(id: &'static str, body: Div) -> impl IntoElement + use<> {
    body.id(id).overflow_y_scrollbar()
}

fn findings(report: &RunReport, cx: &App) -> Div {
    let mut content = v_flex().gap_2();
    if let Some(primary) = &report.analysis().primary {
        content = content.child(render_finding(report, primary, true, cx));
    } else {
        content = append_unrecognized(content, report, cx);
    }
    for finding in &report.analysis().secondary {
        content = content.child(render_finding(report, finding, false, cx));
    }
    content.children(diagnostic_lines(
        "crash-notice",
        report.notices().iter().map(|line| report.redact_text(line)),
    ))
}

fn render_finding(
    report: &RunReport,
    finding: &Finding,
    primary: bool,
    cx: &App,
) -> impl IntoElement + use<> {
    let evidence = finding
        .evidence
        .iter()
        .take(1)
        .map(|item| report.redact_text(&item.text));
    let mods = (!finding.mods.is_empty()).then(|| {
        interpolate(
            tr(cx, "crash.involved-mods"),
            &[("mods", &<[_]>::join(&finding.mods, ", "))],
        )
    });
    finding_section(
        finding.id,
        finding.title_key,
        finding.body_key,
        if primary { &[] } else { &finding.actions },
        evidence,
        primary,
        cx,
    )
    .children(mods.map(|label| Label::new(label).id("crash-involved-mods").text_sm()))
}

fn append_unrecognized(
    mut content: axlauncher_ui::Div,
    report: &RunReport,
    cx: &App,
) -> axlauncher_ui::Div {
    content = content.child(
        Label::new(tr(cx, "crash.unrecognized"))
            .text_lg()
            .font_weight(FontWeight::BOLD),
    );
    let Some(unrecognized) = &report.analysis().unrecognized else {
        return content;
    };
    content
        .children(unrecognized.terminal_exception.iter().map(|text| {
            Label::new(report.redact_text(text))
                .id("crash-terminal-exception")
                .text_sm()
        }))
        .children(diagnostic_lines(
            "crash-suspected-mod",
            unrecognized.suspected_mods.iter().cloned(),
        ))
}

fn finding_section(
    id: &'static str,
    title_key: &'static str,
    body_key: &'static str,
    actions: &[String],
    evidence: impl Iterator<Item = String>,
    primary: bool,
    cx: &App,
) -> axlauncher_ui::Stateful<axlauncher_ui::Div> {
    let title = Label::new(tr(cx, title_key)).id("crash-finding-title");
    let title = if primary {
        title
            .text_lg()
            .text_color(cx.theme().danger)
            .font_weight(FontWeight::BOLD)
    } else {
        title.font_weight(FontWeight::SEMIBOLD)
    };
    v_flex()
        .id(id)
        .gap_2()
        .child(title)
        .child(Label::new(tr(cx, body_key)).id("crash-finding-body"))
        .children(diagnostic_lines(
            "crash-action",
            actions.iter().filter_map(|action| action_label(action, cx)),
        ))
        .children(evidence.enumerate().map(evidence_line))
}

fn evidence_line((index, text): (usize, String)) -> impl IntoElement {
    div()
        .id(ElementId::named_usize("crash-evidence", index))
        .w_full()
        .min_w_0()
        .child(Label::new(text.clone()).text_sm().w_full().truncate())
        .tooltip(move |window, cx| axlauncher_ui::quiet_tooltip(text.clone(), window, cx))
}

fn diagnostic_lines(
    kind: &'static str,
    lines: impl Iterator<Item = String>,
) -> impl Iterator<Item = Label> {
    // Each report's lines keep their order for the lifetime of the dialog.
    lines.enumerate().map(move |(index, text)| {
        Label::new(text)
            .id(ElementId::named_usize(kind, index))
            .text_sm()
    })
}

fn action_label(action: &str, cx: &App) -> Option<String> {
    let key = match action {
        "raise-memory" => "crash.action.raise-memory",
        "review-memory" => "crash.action.review-memory",
        "change-java" => "crash.action.change-java",
        "review-mods" => "crash.action.review-mods",
        "repair-installation" => "crash.action.repair-installation",
        "update-driver" => "crash.action.update-driver",
        "review-world" => "crash.action.review-world",
        "none" => return None,
        _ => return None,
    };
    Some(tr(cx, key).to_owned())
}

fn terminal_title(termination: GameTermination, cx: &App) -> &'static str {
    tr(cx, terminal_title_key(termination))
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/app/src/panel/instances/crash_dialog/view.rs"]
mod tests;
