// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Lookup replies become what Discover shows: a result page, a project page
//! or its versions, or file matches.

use axlauncher_core::desktop::content_catalog::{
    Lookup, Page, ProjectDetails, Query, VersionSummary,
};
use axlauncher_core::desktop::discovery::LookupError;
use axlauncher_ui::{Context, Window};

use super::{Discover, Output, ProjectOutput, ProjectTab, project_content, tr};

impl Discover {
    pub(super) fn finish(
        &mut self,
        query: Query,
        response: Result<Lookup, LookupError>,
        cx: &mut Context<'_, Self>,
    ) {
        self.request = None;
        match response {
            Ok(result) => self.show_results(query, result, cx),
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn show_results(&mut self, query: Query, result: Lookup, cx: &mut Context<'_, Self>) {
        match (query, result) {
            (
                Query::Search {
                    term,
                    kind,
                    order,
                    cursor,
                    ..
                },
                Lookup::Search { page, sources, .. },
            ) => {
                self.stashed = None;
                self.presentation.restart_scroll(cursor.is_none());
                self.output = Some(Output::Search {
                    term,
                    kind,
                    order,
                    page,
                    sources,
                    images: self.renderer.images(cx),
                    paged: cursor.is_some(),
                });
            }
            (Query::Project { .. }, Lookup::Project(project)) => self.show_project(*project, cx),
            (Query::Versions { cursor, .. }, Lookup::Versions(versions)) => {
                self.show_version_page(versions, cursor.is_some())
            }
            (Query::Match { provider, .. }, Lookup::Matches(versions)) => {
                self.output = Some(Output::Matches { provider, versions })
            }
            _ => self.error = Some(tr(cx, "discover.invalid-result").into()),
        }
    }

    fn show_version_page(&mut self, versions: Page<VersionSummary>, paged: bool) {
        if let Some(Output::Project(project)) = &mut self.output {
            project.versions = Ok(versions);
            project.paged = paged;
        }
    }

    pub(super) fn select_tab(&mut self, index: &usize, _: &mut Window, cx: &mut Context<'_, Self>) {
        self.tab = if *index == 0 {
            ProjectTab::Description
        } else {
            ProjectTab::Versions
        };
        cx.notify();
    }

    fn show_project(&mut self, details: ProjectDetails, cx: &mut Context<'_, Self>) {
        let switching = matches!(&self.output, Some(Output::Project(previous))
            if previous.project.counterpart.as_ref().is_some_and(|(source, id)|
                *source == details.project.source && *id == details.project.id));
        if !switching {
            self.tab = ProjectTab::Description;
        }
        self.output = Some(Output::Project(Box::new(self.project_output(details, cx))));
    }

    pub(super) fn project_output(
        &self,
        details: ProjectDetails,
        cx: &mut Context<'_, Self>,
    ) -> ProjectOutput {
        let description = details
            .description
            .map(|description| project_content::document(&self.renderer, description, cx));
        ProjectOutput {
            project: details.project,
            counterpart: details.counterpart,
            description,
            versions: details.versions,
            matching_release: details.matching_release,
            paged: false,
        }
    }
}
