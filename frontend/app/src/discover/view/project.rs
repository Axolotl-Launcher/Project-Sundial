// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A project opened as a full page: its heading, sources, actions, and the
//! description and versions tabs.

use axlauncher_core::desktop::content_catalog::ProjectSummary;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, Context, DesignIcon, Disableable, Div, IconName,
    IntoElement, Label, QuietTabs, Sizable, Window, div, h_flex, img, motion, primary_button,
    project_icon_image, px, secondary_button, v_flex,
};

use super::super::{Discover, ProjectOutput, ProjectTab, project_labels::primary_name, tr};
use super::{PAGE_INSET, PageChange, error_label, muted};

impl Discover {
    pub(super) fn render_full_page_bar(&self, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        let back = if self.is_instance_project() {
            "discover.back-to-instance-content"
        } else {
            "discover.back-to-results"
        };
        h_flex()
            .w_full()
            .flex_shrink_0()
            .px(PAGE_INSET)
            .py_3()
            .child(
                secondary_button("discover-back-to-results", false, cx)
                    .icon(IconName::ArrowLeft)
                    .label(tr(cx, back))
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.change_page(PageChange::Back, window, cx);
                    })),
            )
    }

    pub(super) fn render_project(
        &self,
        output: &ProjectOutput,
        wide: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        project_layout(
            wide,
            self.project_header(output, window, cx),
            self.project_body(output, cx),
            self.project_profile(output, window, cx),
        )
    }

    fn project_header(
        &self,
        output: &ProjectOutput,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let project = &output.project;
        let image = project
            .icon_url
            .as_deref()
            .and_then(|url| self.images.load(url, window, cx))
            .map(img);
        let icon = h_flex()
            .size_20()
            .flex_shrink_0()
            .rounded_2xl()
            .overflow_hidden()
            .justify_center()
            .bg(cx.theme().background)
            .child(project_icon_image(image, px(16.), cx));
        let actions = self.project_actions(project, cx);
        header_surface(cx)
            .child(
                h_flex()
                    .w_full()
                    .gap_4()
                    .child(icon)
                    .child(project_identity(project, cx))
                    .child(actions),
            )
            .when(!project.summary.is_empty(), |header| {
                header.child(axlauncher_ui::drawer_summary(project.summary.clone(), cx))
            })
            .child(
                h_flex()
                    .w_full()
                    .gap_3()
                    .flex_wrap()
                    .justify_between()
                    .child(self.render_project_sources(output, cx))
                    .children(project.follows.map(|count| {
                        axlauncher_ui::card_stat(
                            DesignIcon::Heart,
                            super::super::project_labels::compact_count(count),
                            cx,
                        )
                    })),
            )
    }

    fn project_actions(&self, project: &ProjectSummary, cx: &Context<'_, Self>) -> AnyElement {
        if let Some(action) = self
            .project_modpack_action(project, cx)
            .or_else(|| self.instance_buttons(project, cx))
        {
            return action;
        }
        let project = project.clone();
        primary_button("project-download", false, cx)
            .icon(DesignIcon::Download)
            .label(tr(cx, "discover.download"))
            .on_click(cx.listener(move |view, _, window, cx| {
                view.open_download_dialog(&project, window, cx);
            }))
            .into_any_element()
    }

    fn project_body(
        &self,
        output: &ProjectOutput,
        cx: &Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let selected = usize::from(self.tab == ProjectTab::Versions);
        let tabs = QuietTabs::segmented("catalog-project-section")
            .tab(None, tr(cx, "discover.description"))
            .tab(None, tr(cx, "discover.versions"))
            .selected_index(selected)
            .on_change(cx.listener(Self::select_tab));
        let body = match self.tab {
            ProjectTab::Description => match &output.description {
                Ok(Some(document)) => document.view().scrollable(false).into_any_element(),
                Ok(None) => muted(tr(cx, "discover.no-description"), cx).into_any_element(),
                Err(error) => error_label(error, cx).into_any_element(),
            },
            ProjectTab::Versions => self.render_project_versions(output, cx),
        };
        v_flex()
            .id("catalog-project-tabs")
            .anchor_scroll(Some(self.presentation.versions_anchor.clone()))
            .w_full()
            .min_w_0()
            .gap_4()
            .overflow_hidden()
            .child(tabs)
            .child(motion::slide_section(
                v_flex().w_full().min_w_0().child(body),
                "catalog-project-body",
                selected,
            ))
    }

    fn render_project_versions(
        &self,
        project: &ProjectOutput,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        match &project.versions {
            Ok(pages) => {
                let (number, versions) = pages.numbered_items();
                motion::slide_section(
                    v_flex().w_full().child(self.render_versions(versions, cx)),
                    "catalog-version-page",
                    number,
                )
                .into_any_element()
            }
            Err(error) => v_flex()
                .gap_2()
                .items_start()
                .child(error_label(error, cx))
                .child(
                    Button::new("catalog-retry-versions")
                        .small()
                        .outline()
                        .label(tr(cx, "discover.retry-versions"))
                        .disabled(self.request.is_some())
                        .on_click(
                            cx.listener(|view, _, window, cx| view.retry_listing(window, cx)),
                        ),
                )
                .into_any_element(),
        }
    }
}

pub(super) fn project_layout(
    wide: bool,
    hero: Div,
    main: impl IntoElement,
    profile: Div,
) -> AnyElement {
    let content = if wide {
        h_flex()
            .w_full()
            .gap_5()
            .items_start()
            .child(div().flex_1().min_w_0().child(main))
            .child(div().w(px(304.)).flex_shrink_0().child(profile))
    } else {
        v_flex().w_full().gap_4().child(main).child(profile)
    };
    v_flex()
        .w_full()
        .min_w_0()
        .gap_5()
        .child(hero)
        .child(content)
        .into_any_element()
}

pub(super) fn header_surface(cx: &App) -> Div {
    v_flex()
        .w_full()
        .gap_4()
        .p_5()
        .rounded_2xl()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().group_box)
}

fn project_identity(project: &ProjectSummary, cx: &App) -> Div {
    let identity = project
        .slug
        .as_ref()
        .filter(|slug| *slug != &project.id)
        .map_or_else(
            || project.id.clone(),
            |slug| format!("{slug}  ·  {}", project.id),
        );
    v_flex()
        .flex_1()
        .min_w_0()
        .gap_1()
        .child(
            div()
                .text_2xl()
                .font_weight(axlauncher_ui::FontWeight::BOLD)
                .child(primary_name(project, cx).to_owned()),
        )
        .children(bilingual_name(project, cx))
        .child(
            div()
                .text_xs()
                .truncate()
                .text_color(cx.theme().muted_foreground)
                .child(identity),
        )
}

fn bilingual_name(project: &ProjectSummary, cx: &App) -> Option<Label> {
    let primary = primary_name(project, cx);
    let secondary = [
        project.name_zh.as_deref(),
        project.name_en.as_deref(),
        Some(&project.name),
    ]
    .into_iter()
    .flatten()
    .find(|name| *name != primary)?;
    (!secondary.is_empty()).then(|| {
        Label::new(secondary.to_owned())
            .text_sm()
            .text_color(cx.theme().muted_foreground)
    })
}
