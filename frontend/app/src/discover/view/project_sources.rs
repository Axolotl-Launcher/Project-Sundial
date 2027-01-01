// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::{AnyElement, Context, IntoElement, QuietTabs, Window};

use super::{Discover, Output, ProjectOutput, ProjectSummary, Provider, muted, provider_label};

pub(super) fn source_tabs(mut sources: [(Provider, String); 2], selected: Provider) -> QuietTabs {
    sources.sort_by_key(|(provider, _)| *provider);
    let [(first, left), (_, right)] = sources;
    QuietTabs::segmented("catalog-project-source")
        .tab(None, left)
        .tab(None, right)
        .selected_index(usize::from(selected != first))
}

impl Discover {
    pub(super) fn render_project_sources(
        &self,
        output: &ProjectOutput,
        selected: Provider,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let Some(other) = &output.counterpart else {
            return muted(Self::source_tab_label(&output.project, cx), cx).into_any_element();
        };
        let sources = [&output.project, other]
            .map(|project| (project.source, Self::source_tab_label(project, cx)));
        source_tabs(sources, selected)
            .on_change(cx.listener(Self::select_project_source))
            .into_any_element()
    }

    fn select_project_source(
        &mut self,
        index: &usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(Output::Project(output)) = &self.output else {
            return;
        };
        let Some(other) = &output.counterpart else {
            return;
        };
        let selected = usize::from(output.project.source > other.source);
        if *index == selected || self.request.is_some() {
            return;
        }
        let (source, key) = (other.source, other.id.clone());
        self.project(source, key, window, cx);
    }

    fn source_tab_label(project: &ProjectSummary, cx: &axlauncher_ui::App) -> String {
        let source = provider_label(project.source);
        project.downloads.map_or_else(
            || source.to_owned(),
            |downloads| {
                format!(
                    "{source} · {}",
                    super::super::project_labels::compact_count(downloads, cx)
                )
            },
        )
    }
}
