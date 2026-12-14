// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A project opened as a full page: its heading, sources, actions, and the
//! description and versions tabs.

use axlauncher_core::desktop::content_catalog::{ProjectSummary, Provider};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, Context, Disableable, ElementId, IntoElement, Label,
    QuietTabs, Sizable, toolbar_surface, v_flex,
};

use super::super::{
    Discover, ProjectOutput, ProjectTab, project_labels::primary_name, provider_label, tr,
};
use super::{error_label, muted};

impl Discover {
    pub(super) fn render_project(
        &self,
        project: &ProjectOutput,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let tabs = ["discover.description", "discover.versions"]
            .into_iter()
            .fold(QuietTabs::folder("catalog-project-section"), |tabs, key| {
                tabs.tab(None, tr(cx, key))
            })
            .selected_index(usize::from(self.tab == ProjectTab::Versions))
            .on_change(cx.listener(Self::select_tab));
        // The selected folder tab takes the page color, so the row sits on a raised band.
        let tabs = toolbar_surface(cx)
            .rounded_t_lg()
            .pt_2()
            .pb_0()
            .px_3()
            .child(tabs);
        let body = match self.tab {
            ProjectTab::Description => match &project.description {
                Ok(Some(document)) => document.view().scrollable(false).into_any_element(),
                Ok(None) => muted(tr(cx, "discover.no-description"), cx).into_any_element(),
                Err(error) => error_label(error, cx).into_any_element(),
            },
            ProjectTab::Versions => self.render_project_versions(project, cx),
        };
        v_flex()
            .gap_3()
            .child(project_heading(&project.project, cx))
            .child(self.render_project_sources(project, cx))
            .children(
                self.project_modpack_action(&project.project, cx)
                    .or_else(|| self.instance_buttons(&project.project, cx)),
            )
            .child(tabs)
            .child(body)
            .into_any_element()
    }

    fn render_project_versions(
        &self,
        project: &ProjectOutput,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        match &project.versions {
            Ok(page) => v_flex()
                .gap_2()
                .child(self.render_versions(&page.items, None, cx))
                .children(self.render_pagination(project.paged, page.next.clone(), cx))
                .into_any_element(),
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
                        .on_click(cx.listener(|view, _, window, cx| view.page(None, window, cx))),
                )
                .into_any_element(),
        }
    }

    pub(super) fn project_button(
        &self,
        namespace: &'static str,
        provider: Provider,
        id: &str,
        project_id: &str,
        cx: &Context<'_, Self>,
    ) -> Button {
        let key = project_id.to_owned();
        Button::new(ElementId::Name(
            format!("{namespace}:{}:{id}", provider_label(provider)).into(),
        ))
        .outline()
        .small()
        .flex_shrink_0()
        .label(tr(cx, "discover.view-project"))
        .disabled(self.request.is_some())
        .on_click(
            cx.listener(move |view, _, window, cx| view.project(provider, key.clone(), window, cx)),
        )
    }
}

fn project_heading(project: &ProjectSummary, cx: &App) -> impl IntoElement + use<> {
    let identity = project.slug.as_ref().map_or_else(
        || project.id.clone(),
        |slug| format!("{} · {slug}", project.id),
    );
    v_flex()
        .min_w_0()
        .gap_1()
        .child(Label::new(primary_name(project, cx).to_owned()).text_sm())
        .children(bilingual_name(project, cx))
        .child(muted(identity, cx))
        .when(!project.summary.is_empty(), |header| {
            header.child(muted(project.summary.clone(), cx))
        })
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
