// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::content::{ContentPlan, PlanNoteKind, ProjectRef};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, ButtonVariants, Context, ElementId, IconName,
    IntoElement, Sizable, div, v_flex,
};

use super::super::rows::requested_root;
use super::{Review, display_name};
use crate::byte_size::byte_size;
use crate::i18n::{interpolate, tr};

fn selected_state(plan: &ContentPlan, project: &ProjectRef) -> &'static str {
    if plan.enables().any(|(item, _)| item == project) {
        "content-cart.needs-enable"
    } else if plan
        .unresolved()
        .iter()
        .any(|item| item.project.as_ref() == Some(project))
    {
        "content-cart.unresolved-group"
    } else {
        "content-cart.installed"
    }
}

impl Review {
    fn toggle_sources(&mut self, id: &str) {
        if !self.expanded.remove(id) {
            self.expanded.insert(id.to_owned());
        }
    }

    pub(super) fn selected_detail(
        &self,
        project: &ProjectRef,
        cx: &Context<'_, Self>,
    ) -> (AnyElement, Option<String>) {
        let Some(plan) = &self.plan else {
            return (tr(cx, "content-cart.checking").into_any_element(), None);
        };
        let install = plan
            .installs()
            .find(|(item, _, _)| requested_root(item, plan.notes()).unwrap_or(item) == project);
        let (actual, label) = match install {
            Some((item, label, _)) => (item, label),
            None => (project, tr(cx, selected_state(plan, project))),
        };
        let detail = self.project_detail(plan, actual, label, cx);
        (detail, plan.install_bytes(actual).map(byte_size))
    }

    pub(super) fn project_detail(
        &self,
        plan: &ContentPlan,
        project: &ProjectRef,
        label: &str,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        v_flex()
            .gap_1()
            .child(version_detail(plan, project, label, cx))
            .children(self.source_line(
                plan,
                project.as_str(),
                plan.sources().required_by(project),
                false,
                cx,
            ))
            .children(self.suggested_sources(plan, project, cx))
            .into_any_element()
    }

    pub(super) fn suggested_sources(
        &self,
        plan: &ContentPlan,
        project: &ProjectRef,
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        self.source_line(
            plan,
            project.as_str(),
            plan.sources().suggested_by(project),
            true,
            cx,
        )
    }

    pub(super) fn source_line<'a>(
        &self,
        plan: &ContentPlan,
        project: &str,
        parents: impl Iterator<Item = &'a ProjectRef>,
        optional: bool,
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        let names: Vec<_> = parents.map(|parent| display_name(plan, parent)).collect();
        let first = *names.first()?;
        let key = match (optional, names.len()) {
            (false, 1) => "content-cart.required-by",
            (true, 1) => "content-cart.suggested-by",
            (false, _) => "content-cart.required-by-many",
            (true, _) => "content-cart.suggested-by-many",
        };
        let label = interpolate(
            tr(cx, key),
            &[("name", first), ("count", &names.len().to_string())],
        );
        let line = v_flex()
            .items_start()
            .min_w_0()
            .text_sm()
            .text_color(cx.theme().muted_foreground);
        if names.len() == 1 {
            return Some(line.child(label).into_any_element());
        }
        let id = format!("{optional}:{project}");
        let open = self.expanded.contains(&id);
        let button = Button::new(ElementId::from((
            ElementId::from("dependency-sources"),
            id.clone(),
        )))
        .ghost()
        .small()
        .label(label)
        .icon(if open {
            IconName::ChevronUp
        } else {
            IconName::ChevronDown
        })
        .on_click(cx.listener(move |view, _, _, cx| {
            view.toggle_sources(&id);
            cx.notify();
        }));
        Some(
            line.child(button)
                .when(open, |line| {
                    line.child(
                        div()
                            .w_full()
                            .child(names.join(tr(cx, "discover.list-separator"))),
                    )
                })
                .into_any_element(),
        )
    }
}

/// The planned version with any note on how it was chosen.
fn version_detail(plan: &ContentPlan, project: &ProjectRef, version: &str, cx: &App) -> String {
    let notes = plan
        .notes()
        .iter()
        .filter(|note| &note.project == project)
        .map(|note| match &note.kind {
            PlanNoteKind::Beta => tr(cx, "content-cart.beta").to_owned(),
            PlanNoteKind::Alpha => tr(cx, "content-cart.alpha").to_owned(),
            PlanNoteKind::PinnedFallback => tr(cx, "content-cart.pinned-fallback").to_owned(),
            PlanNoteKind::SourceFallback { .. } => {
                let source = project
                    .platform()
                    .map(|platform| crate::project_content::provider_label(platform.into()))
                    .unwrap_or_default();
                interpolate(
                    tr(cx, "content-cart.source-fallback"),
                    &[("source", source)],
                )
            }
        });
    std::iter::once(version.to_owned())
        .chain(notes)
        .collect::<Vec<_>>()
        .join(tr(cx, "discover.list-separator"))
}
