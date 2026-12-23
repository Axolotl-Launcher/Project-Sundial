// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Keep the result area in place while its placeholder gives way to content.

use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, Div, IntoElement, ListRowKind, Skeleton, Window, div,
    h_flex, list_art, list_primary, list_row, motion, px, relative, skeleton_line, v_flex,
};

use super::super::presentation::{LIST_ROW_HEIGHT, ResultLayout};
use super::results::{category_column, list_surface, stats_column};
use super::{Discover, Output, profile::profile_placeholder, project};

const LOADING_ROWS: usize = 8;

impl Discover {
    pub(super) fn result_surface(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        if self.stashed.is_some() {
            return self.project_surface(window, cx);
        }
        let output = match &self.output {
            Some(Output::Search { pages, images, .. }) => {
                Some(self.render_search_output(pages, images, window, cx))
            }
            _ if self.request.is_some() => None,
            _ => return None,
        };
        let layout = self.presentation.layout();
        let content = motion::loading_swap("catalog-load", output, window, cx, |cx| match layout {
            ResultLayout::List => list_placeholder(cx),
            ResultLayout::Grid => self.grid_placeholder(cx),
        });
        let results = motion::slide_section(
            div().w_full().child(content),
            "discover-results-layout",
            usize::from(layout == ResultLayout::Grid),
        );
        Some(
            motion::slide_section(
                div().w_full().child(results),
                "catalog-category",
                self.kind_index(cx),
            )
            .into_any_element(),
        )
    }

    fn project_surface(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        let wide = window.viewport_size().width >= px(1040.);
        let loading = self.loading_project();
        let output = match &self.output {
            Some(Output::Project(output)) => Some(output),
            _ if loading => None,
            _ => return None,
        };
        // Keep the source tabs mounted so their indicator follows the pending selection.
        let header = match output {
            Some(output) => self.project_header(output, window, cx),
            None => header_placeholder(cx),
        };
        let content = output.filter(|_| !loading).map(|output| {
            project::project_columns(
                wide,
                self.project_body(output, cx),
                self.project_profile(output, window, cx),
            )
            .into_any_element()
        });
        let body = motion::loading_swap("catalog-project-load", content, window, cx, |cx| {
            project_placeholder(wide, cx)
        });
        let body = match output {
            Some(output) => source_content(output.project.source, body),
            None => body,
        };
        Some(
            v_flex()
                .pt_4()
                .w_full()
                .min_w_0()
                .gap_5()
                .child(header)
                .child(body)
                .into_any_element(),
        )
    }
}

fn source_content(source: super::Provider, body: AnyElement) -> AnyElement {
    let columns = div()
        .w_full()
        .debug_selector(|| "project-source-content".into())
        .child(body);
    div()
        .w_full()
        .overflow_hidden()
        .child(motion::slide_section(
            columns,
            "catalog-project-provider",
            source as usize,
        ))
        .into_any_element()
}

fn project_placeholder(wide: bool, cx: &App) -> AnyElement {
    let fill = cx.theme().secondary_hover;
    let main = v_flex()
        .id("project-loading-description")
        .w_full()
        .gap_4()
        .child(
            div()
                .id("tabs")
                .child(Skeleton::new().w(px(112.)).h_9().rounded_xl().bg(fill)),
        )
        .child(
            div()
                .id("heading")
                .w(relative(0.42))
                .child(Skeleton::new().h_6().rounded_md().bg(fill)),
        )
        .child(skeleton_line("first", 0.96, cx))
        .child(skeleton_line("second", 0.88, cx))
        .child(skeleton_line("third", 0.61, cx))
        .child(Skeleton::new().h_32().rounded_xl().bg(cx.theme().secondary))
        .child(skeleton_line("last", 0.78, cx));
    project::project_columns(wide, main, profile_placeholder(cx)).into_any_element()
}

fn header_placeholder(cx: &App) -> Div {
    let fill = cx.theme().secondary_hover;
    let identity = v_flex()
        .id("project-loading-identity")
        .flex_1()
        .min_w_0()
        .gap_3()
        .child(
            Skeleton::new()
                .w(relative(0.52))
                .max_w(px(320.))
                .h_6()
                .rounded_md()
                .bg(fill),
        )
        .child(skeleton_line("metadata", 0.32, cx));
    project::header_surface(cx)
        .child(
            h_flex()
                .w_full()
                .gap_4()
                .child(
                    div()
                        .id("project-loading-icon")
                        .child(Skeleton::new().size_20().rounded_2xl().bg(fill)),
                )
                .child(identity)
                .child(
                    div()
                        .id("project-loading-action")
                        .child(Skeleton::new().w_24().h_9().rounded_xl().bg(fill)),
                ),
        )
        .child(
            h_flex()
                .h_6()
                .child(skeleton_line("project-loading-summary", 0.82, cx)),
        )
        .child(
            h_flex()
                .h_5()
                .justify_between()
                .child(skeleton_line("project-loading-source", 0.18, cx))
                .child(skeleton_line("project-loading-follows", 0.08, cx)),
        )
}

fn list_placeholder(cx: &App) -> AnyElement {
    list_surface(
        (0..LOADING_ROWS)
            .map(|index| loading_row(index, cx))
            .collect(),
        cx,
    )
}

fn loading_row(index: usize, cx: &App) -> AnyElement {
    let kind = ListRowKind::Resource;
    let fill = cx.theme().secondary_hover;
    let line = || Skeleton::new().h_3().rounded_md().bg(fill);
    let title = if index.is_multiple_of(2) { 0.48 } else { 0.35 };
    list_row(("catalog-loading-row", index), kind, index, false, cx)
        .min_h(LIST_ROW_HEIGHT)
        .h(LIST_ROW_HEIGHT)
        .py_0()
        .child(list_art(kind, cx).child(Skeleton::new().size_full().bg(fill)))
        .child(
            list_primary(kind, div().w(relative(title)).child(line().h_4()))
                .child(div().w(relative(0.82)).child(line())),
        )
        .child(category_column().child(line().w(relative(0.72))))
        .child(
            stats_column()
                .gap_3()
                .child(div().id("downloads").flex_1().child(line()))
                .child(div().id("follows").flex_1().child(line())),
        )
        .child(line().w_24().h_8().rounded_full().flex_shrink_0())
        .into_any_element()
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/discover/view/loading.rs"]
mod tests;
