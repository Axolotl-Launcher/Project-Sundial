// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Guide, actions, logs::Reader, steps};
use crate::i18n::{interpolate, tr};
use axlauncher_core::desktop::diagnostics::{Finding, LogLocation, RunReport};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Div, ElementId, Entity, FontWeight, Label, QuietTabs, ScrollableElement,
    SurfaceLevels, Window, compact_secondary_button, div, h_flex, motion, open_quiet_dialog, px,
    v_flex,
};
use std::{cell::Cell, rc::Rc};

mod heading;

pub(super) fn open(guide: Guide, window: &mut Window, cx: &mut App) {
    let share: Option<super::logs::ShareLog> =
        guide.action.is_some().then_some(super::share::send_mclogs);
    let reader = guide
        .report
        .as_ref()
        .map(|report| cx.new(|cx| Reader::from_report(report, share, window, cx)));
    show(guide, reader, window, cx);
}

pub(super) fn show(
    guide: Guide,
    reader: Option<Entity<Reader>>,
    window: &mut Window,
    cx: &mut App,
) {
    let tab = reader
        .as_ref()
        .map(|reader| reader.read(cx).guide_tab.clone())
        .unwrap_or_default();
    let focus = cx.focus_handle();
    let has_logs = reader
        .as_ref()
        .is_some_and(|reader| reader.read(cx).has_logs());
    let initial = focus.clone();
    open_quiet_dialog(window, cx, move |dialog, window, cx| {
        let size = window.viewport_size();
        let wide = size.width >= super::SPLIT_WIDTH;
        let width = if wide { px(918.) } else { px(588.) }.min(size.width - px(32.));
        let height = if has_logs { px(422.) } else { px(252.) };
        let top = if wide { px(160.) } else { px(256.) };
        let height = (size.height - top).max(px(168.)).min(height);
        let body = v_flex()
            .w_full()
            .min_w_0()
            .gap_3()
            .child(heading::heading(&guide, wide, cx));
        let body = if wide {
            let right = v_flex()
                .w(px(334.))
                .h_full()
                .flex_shrink_0()
                .pl_5()
                .border_l_1()
                .border_color(cx.theme().border)
                .gap_4()
                .child(Label::new(tr(cx, "crash.guide")).font_weight(FontWeight::BOLD))
                .child(suggestions(&guide, cx))
                .child(actions::buttons(&guide, window, cx));
            body.child(
                h_flex()
                    .w_full()
                    .h(height)
                    .gap_5()
                    .items_stretch()
                    .debug_selector(|| "crash-split".into())
                    .child(diagnosis(&guide, reader.clone(), height, window, cx))
                    .child(right),
            )
        } else {
            body.child(pages(&guide, reader.clone(), &tab, height, window, cx))
        };
        let body = body.when_some(reader.clone().filter(|_| has_logs), |body, reader| {
            super::logs::shortcuts(body, reader, (!wide).then(|| tab.clone()), &focus)
        });
        dialog.width(width).on_ok(|_, _, _| false).child(body)
    });
    if has_logs {
        initial.focus(window, cx);
    }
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
    let source = reader.clone();
    let tabs = QuietTabs::segmented("crash-tabs")
        .tab(None, tr(cx, "crash.diagnosis"))
        .tab(None, tr(cx, "crash.guide"))
        .selected_index(tab.get())
        .on_change(move |index, window, cx| {
            if let Some(reader) = &source {
                reader.update(cx, Reader::dismiss_share);
            }
            selected.set(*index);
            window.refresh();
        });
    let page = v_flex()
        .h(height)
        .min_w_0()
        .debug_selector(|| "crash-tab-body".into());
    let page = if tab.get() == 0 {
        page.child(diagnosis(guide, reader, height, window, cx))
    } else {
        page.child(suggestions(guide, cx))
    };
    v_flex()
        .gap_3()
        .child(tabs)
        .child(motion::slide_pane(page, "crash-pages", tab.get()))
        .child(actions::buttons(guide, window, cx))
}

fn diagnosis(
    guide: &Guide,
    reader: Option<Entity<Reader>>,
    height: axlauncher_ui::Pixels,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let column = v_flex()
        .min_w_0()
        .flex_1()
        .h_full()
        .gap_2()
        .debug_selector(|| "crash-diagnosis".into());
    let Some(reader) = reader else {
        return column.child(advice(guide, None, cx));
    };
    if !reader.read(cx).has_logs() {
        return column
            .child(advice(guide, Some(&reader), cx))
            .child(actions::no_log_output(guide, cx));
    }
    let expanded = height >= px(352.) || !reader.read(cx).search_open();
    let amount = super::transition_progress("crash-summary-open", expanded, window, cx);
    let summary_height = if guide.report.as_ref().is_some_and(|report| {
        !report.analysis().secondary.is_empty() || !report.notices().is_empty()
    }) {
        height / 2.
    } else {
        px(138.)
    };
    column
        .gap(px(8. * amount))
        .when(amount > 0., |column| {
            column.child(
                v_flex()
                    .w_full()
                    .min_h_0()
                    .max_h(summary_height * amount)
                    .opacity(amount)
                    .debug_selector(|| "crash-summary".into())
                    .child(advice(guide, Some(&reader), cx)),
            )
        })
        .child(div().flex_1().min_h(px(164.)).w_full().child(reader))
}

fn advice(guide: &Guide, reader: Option<&Entity<Reader>>, cx: &App) -> impl IntoElement + use<> {
    let body = v_flex().min_w_0().min_h_0().gap_3().pr_2();
    let body = if let (Some(report), Some(reader)) = (&guide.report, reader) {
        body.h_auto().child(findings(report, reader, cx))
    } else {
        let (message, detail) = steps::without_report(guide, cx);
        body.flex_1()
            .child(Label::new(message).selectable(true))
            .children(detail.map(|text| Label::new(text).text_sm().selectable(true)))
            .child(
                Label::new(tr(cx, "crash.no-report"))
                    .text_sm()
                    .text_color(cx.theme().muted_foreground),
            )
    };
    scroll_panel("crash-advice", body)
}

fn suggestions(guide: &Guide, cx: &App) -> impl IntoElement + use<> {
    scroll_panel("crash-suggestions", steps::suggestions(guide, cx))
}

fn scroll_panel(id: &'static str, body: Div) -> impl IntoElement + use<> {
    body.id(id).overflow_y_scrollbar()
}

fn findings(report: &RunReport, reader: &Entity<Reader>, cx: &App) -> Div {
    let analysis = report.analysis();
    let primary = analysis
        .primary
        .as_ref()
        .map(|finding| render_finding(report, finding, true, reader, cx));
    let secondary = analysis
        .secondary
        .iter()
        .map(|finding| render_finding(report, finding, false, reader, cx));
    let mut content = finding_list(primary, secondary, cx);
    if analysis.primary.is_none() {
        content = append_unrecognized(content, report, reader, cx);
    }
    content.when(!report.notices().is_empty(), |content| {
        content.child(
            v_flex()
                .gap_1()
                .text_color(cx.theme().muted_foreground)
                .child(
                    Label::new(tr(cx, "crash.notices"))
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .children(diagnostic_lines(
                    "crash-notice",
                    report.notices().iter().map(|line| report.redact_text(line)),
                )),
        )
    })
}

fn finding_list(
    primary: Option<impl IntoElement>,
    secondary: impl ExactSizeIterator<Item = impl IntoElement>,
    cx: &App,
) -> Div {
    let list = v_flex().min_w_0().gap_3();
    if primary.is_none() && secondary.len() == 0 {
        return list.child(
            Label::new(tr(cx, "crash.unrecognized"))
                .text_lg()
                .font_weight(FontWeight::BOLD),
        );
    }
    list.children(primary).children(secondary)
}

struct Jump {
    location: LogLocation,
    reader: Entity<Reader>,
}

fn render_finding(
    report: &RunReport,
    finding: &Finding,
    primary: bool,
    reader: &Entity<Reader>,
    cx: &App,
) -> impl IntoElement + use<> {
    let evidence = report.evidence_excerpt(finding).into_iter().map(|line| {
        let target = LogLocation::for_finding(finding).map(|location| Jump {
            location,
            reader: reader.clone(),
        });
        evidence_line(0, line, target, cx)
    });
    let mods = (!finding.mods.is_empty()).then(|| {
        interpolate(
            tr(cx, "crash.involved-mods"),
            &[(
                "mods",
                &report.redact_text(&<[_]>::join(&finding.mods, ", ")),
            )],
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
    content: axlauncher_ui::Div,
    report: &RunReport,
    reader: &Entity<Reader>,
    cx: &App,
) -> axlauncher_ui::Div {
    let Some(unrecognized) = &report.analysis().unrecognized else {
        return content;
    };
    content
        .children(report.primary_excerpt().map(|text| {
            let target = report.primary_location().map(|location| Jump {
                location,
                reader: reader.clone(),
            });
            evidence_line(0, text, target, cx)
        }))
        .children(diagnostic_lines(
            "crash-suspected-mod",
            unrecognized
                .suspected_mods
                .iter()
                .map(|name| report.redact_text(name)),
        ))
}

fn finding_section(
    id: &'static str,
    title_key: &'static str,
    body_key: &'static str,
    actions: &[String],
    evidence: impl Iterator<Item = impl IntoElement>,
    primary: bool,
    cx: &App,
) -> axlauncher_ui::Stateful<axlauncher_ui::Div> {
    let title = if primary {
        Label::new(tr(cx, title_key))
            .text_lg()
            .text_color(SurfaceLevels::current(cx).danger_text)
            .font_weight(FontWeight::BOLD)
    } else {
        Label::new(super::possible_cause(title_key, cx)).font_weight(FontWeight::SEMIBOLD)
    };
    v_flex()
        .id(id)
        .flex_shrink_0()
        .min_w_0()
        .gap_1()
        .child(title.id("crash-finding-title"))
        .child(Label::new(tr(cx, body_key)).id("crash-finding-body"))
        .children(diagnostic_lines(
            "crash-action",
            actions
                .iter()
                .filter_map(|action| steps::action_label(action, cx)),
        ))
        .children(evidence)
}

fn evidence_line(
    index: usize,
    text: String,
    target: Option<Jump>,
    cx: &App,
) -> impl IntoElement + use<> {
    let location = target.map(|jump| {
        let label = format!("{}:{}", jump.location.name, jump.location.line);
        compact_secondary_button(("crash-jump", index), false, cx)
            .accessibility_label(format!("{} · {label}", tr(cx, "crash.jump")))
            .label(label)
            .tooltip(tr(cx, "crash.jump"))
            .on_click(move |_, window, cx| {
                jump.reader
                    .update(cx, |reader, cx| reader.reveal(jump.location, cx));
                window.refresh();
            })
    });
    h_flex()
        .w_full()
        .min_w_0()
        .gap_2()
        .children(location)
        .child(
            div()
                .id(ElementId::named_usize("crash-evidence", index))
                .flex_1()
                .min_w_0()
                .child(
                    Label::new(text.clone())
                        .text_sm()
                        .w_full()
                        .whitespace_normal()
                        .line_clamp(2)
                        .text_ellipsis(),
                )
                .tooltip(move |window, cx| axlauncher_ui::quiet_tooltip(text.clone(), window, cx)),
        )
}

fn diagnostic_lines(
    kind: &'static str,
    lines: impl Iterator<Item = String>,
) -> impl Iterator<Item = Label> {
    lines.enumerate().map(move |(index, text)| {
        Label::new(text)
            .id(ElementId::named_usize(kind, index))
            .text_sm()
    })
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/app/src/panel/instances/crash_dialog/view.rs"]
mod tests;
