// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The review's main column: the selected projects, the dependency check,
//! optional dependencies and anything that still needs the player.

use std::collections::BTreeSet;

use axlauncher_core::desktop::content::{ContentPlan, PlanNoteKind, ProjectRef, Suggestion};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, ButtonVariants, Checkbox, Context, Disableable,
    ElementId, IconName, IntoElement, Label, Pagination, Render, Sizable, TagKind, Window,
    checkout_bar, checkout_card, checkout_close, checkout_columns, checkout_heading, checkout_page,
    checkout_row, checkout_row_name, checkout_state, checkout_title, checkout_value, h_flex,
    shortcut_hint, tag, v_flex,
};

use super::unresolved::unresolved_section;
use super::{Review, ReviewEvent, State};
use crate::byte_size::byte_size;
use crate::i18n::{interpolate, tr};

const OPTIONAL_PAGE_SIZE: usize = 8;

impl Render for Review {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let main = v_flex()
            .gap_8()
            .children(self.world_picker(cx))
            .child(self.selected_section(window, cx))
            .children(self.plan.clone().map(|plan| self.plan_sections(&plan, cx)));
        checkout_page()
            .child(self.top_bar(cx))
            .child(checkout_title(tr(cx, "content-cart.checkout-title"), cx))
            .child(checkout_columns(main, self.summary(cx)))
    }
}

impl Review {
    fn top_bar(&self, cx: &mut Context<'_, Self>) -> impl IntoElement + use<> {
        let leaving = self.state != State::Installing;
        checkout_bar()
            .child(
                Button::new("content-cart-continue")
                    .ghost()
                    .icon(IconName::ArrowLeft)
                    .label(tr(cx, "content-cart.continue"))
                    .disabled(!leaving)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ReviewEvent::Close))),
            )
            .child(
                h_flex().gap_3().child(shortcut_hint("Esc", cx)).child(
                    checkout_close(
                        "content-cart-close",
                        tr(cx, "content-cart.close-review"),
                        cx,
                    )
                    .disabled(!leaving)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ReviewEvent::Close))),
                ),
            )
    }

    /// The projects the player chose, each removable from the pending list.
    fn selected_section(&self, window: &mut Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let count = interpolate(
            tr(cx, "content-cart.count"),
            &[("count", &self.request.roots.len().to_string())],
        );
        let rows: Vec<_> = self
            .request
            .roots
            .iter()
            .map(|project| self.selected_row(project, window, cx))
            .collect();
        v_flex()
            .gap_4()
            .child(checkout_heading(
                tr(cx, super::summary::selected_key(self.request.kind)),
                Some(tag(
                    "content-cart-selected-count",
                    TagKind::Primary,
                    count,
                    cx,
                )),
                cx,
            ))
            .child(checkout_card(cx).children(rows))
            .into_any_element()
    }

    fn selected_row(
        &self,
        project: &ProjectRef,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let entry = self.request.labels.get(project);
        let name = self
            .plan
            .as_ref()
            .and_then(|plan| plan.project_name(project))
            .or(entry.map(|entry| entry.name.as_str()))
            .unwrap_or(project.as_str())
            .to_owned();
        let version = self
            .plan
            .as_ref()
            .and_then(|plan| plan.installs().find(|(item, _, _)| *item == project))
            .map_or_else(
                || tr(cx, "content-cart.checking").to_owned(),
                |(_, label, _)| label.to_owned(),
            );
        let size = self
            .plan
            .as_ref()
            .and_then(|plan| plan.install_bytes(project))
            .map(byte_size);
        let icon = super::row_icon(entry, &self.request.images, window, cx);
        let label = interpolate(tr(cx, "content-cart.remove"), &[("name", &name)]);
        let removed = project.clone();
        checkout_row(
            ElementId::from((
                ElementId::from("content-cart-selected"),
                project.as_str().to_owned(),
            )),
            icon,
            checkout_row_name(name, cx),
            version,
            cx,
        )
        .children(size.map(|size| checkout_value(size, cx)))
        .child(
            Button::new(ElementId::from((
                ElementId::from("content-cart-remove"),
                project.as_str().to_owned(),
            )))
            .ghost()
            .small()
            .icon(IconName::Close)
            .accessibility_label(label.clone())
            .tooltip(label)
            .disabled(self.state == State::Installing)
            .on_click(
                cx.listener(move |_, _, _, cx| cx.emit(ReviewEvent::Remove(removed.clone()))),
            ),
        )
        .into_any_element()
    }

    fn plan_sections(&self, plan: &ContentPlan, cx: &mut Context<'_, Self>) -> AnyElement {
        v_flex()
            .gap_8()
            .child(self.dependency_section(plan, cx))
            .children(self.optionals(plan, cx))
            .children(unresolved_section(plan, cx))
            .into_any_element()
    }

    /// Dependencies the plan adds, enables or finds already installed.
    fn dependency_section(&self, plan: &ContentPlan, cx: &App) -> AnyElement {
        let roots: BTreeSet<_> = self.request.roots.iter().collect();
        let mut rows: Vec<AnyElement> = plan
            .installs()
            .filter(|(project, _, _)| !roots.contains(project))
            .map(|(project, label, _)| {
                let detail = install_detail(plan, project, label, cx);
                dependency_row(
                    plan,
                    project,
                    "content-cart.needs-download",
                    &detail,
                    false,
                    cx,
                )
            })
            .collect();
        rows.extend(plan.enables().map(|(project, _)| {
            let detail = tr(cx, "content-cart.enable-detail");
            dependency_row(plan, project, "content-cart.needs-enable", detail, true, cx)
        }));
        rows.extend(plan.satisfied().map(|(project, _)| {
            let detail = tr(cx, "content-cart.satisfied-detail");
            dependency_row(plan, project, "content-cart.installed", detail, true, cx)
        }));
        let passed = plan.unresolved().is_empty();
        let status = h_flex()
            .gap_1p5()
            .text_sm()
            .child(checkout_state(passed, cx).size_4())
            .child(tr(
                cx,
                if passed {
                    "content-cart.check-passed"
                } else {
                    "content-cart.unresolved-group"
                },
            ));
        let body = if rows.is_empty() {
            muted(tr(cx, "content-cart.no-dependencies"), cx).into_any_element()
        } else {
            checkout_card(cx).children(rows).into_any_element()
        };
        v_flex()
            .gap_4()
            .child(checkout_heading(
                tr(cx, "content-cart.dependency-check"),
                Some(status),
                cx,
            ))
            .child(body)
            .into_any_element()
    }

    fn optionals(&self, plan: &ContentPlan, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        let pages = optional_pages(plan);
        if pages == 0 {
            return None;
        }
        let rows = plan
            .optional()
            .iter()
            .skip((self.optional_page - 1) * OPTIONAL_PAGE_SIZE)
            .take(OPTIONAL_PAGE_SIZE);
        Some(
            v_flex()
                .gap_4()
                .child(checkout_heading(
                    tr(cx, "content-cart.optional-group"),
                    None::<AnyElement>,
                    cx,
                ))
                .child(
                    checkout_card(cx)
                        .p_4()
                        .gap_2()
                        .children(rows.map(|suggestion| self.optional(plan, suggestion, cx))),
                )
                .when(pages > 1, |column| {
                    column.child(
                        Pagination::new("content-cart-optional-pages")
                            .current_page(self.optional_page)
                            .total_pages(pages)
                            .on_click(cx.listener(Self::select_optional_page)),
                    )
                })
                .into_any_element(),
        )
    }

    fn select_optional_page(&mut self, page: &usize, _: &mut Window, cx: &mut Context<'_, Self>) {
        self.optional_page = *page;
        cx.notify();
    }

    fn optional(
        &self,
        plan: &ContentPlan,
        suggestion: &Suggestion,
        cx: &mut Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let project = suggestion.project.clone();
        Checkbox::new(ElementId::from((
            ElementId::from("content-cart-optional"),
            project.as_str().to_owned(),
        )))
        .label(display_name(plan, &project).to_owned())
        .checked(self.accepted.contains(&project))
        .disabled(self.state != State::Ready)
        .on_click(cx.listener(move |view, checked: &bool, window, cx| {
            view.change_optional(project.clone(), *checked, window, cx)
        }))
    }
}

pub(super) fn optional_pages(plan: &ContentPlan) -> usize {
    plan.optional().len().div_ceil(OPTIONAL_PAGE_SIZE)
}

pub(super) fn display_name<'a>(plan: &'a ContentPlan, project: &'a ProjectRef) -> &'a str {
    plan.project_name(project).unwrap_or(project.as_str())
}

/// The planned version with any note on how it was chosen.
fn install_detail(plan: &ContentPlan, project: &ProjectRef, version: &str, cx: &App) -> String {
    let notes = plan
        .notes()
        .iter()
        .filter(|note| &note.project == project)
        .map(|note| match &note.kind {
            PlanNoteKind::PreRelease => tr(cx, "content-cart.prerelease").to_owned(),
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

fn dependency_row(
    plan: &ContentPlan,
    project: &ProjectRef,
    state: &'static str,
    detail: &str,
    satisfied: bool,
    cx: &App,
) -> AnyElement {
    let kind = if satisfied {
        TagKind::Neutral
    } else {
        TagKind::Primary
    };
    let id = ElementId::from((ElementId::from(state), project.as_str().to_owned()));
    let name = checkout_row_name(display_name(plan, project).to_owned(), cx).child(tag(
        id.clone(),
        kind,
        tr(cx, state),
        cx,
    ));
    checkout_row(
        id,
        initial_icon(display_name(plan, project), cx),
        name,
        detail.to_owned(),
        cx,
    )
    .child(checkout_state(true, cx).size_5())
    .into_any_element()
}

/// The dependency's initial in its well; the plan carries no icon for it.
pub(super) fn initial_icon(name: &str, cx: &App) -> impl IntoElement + use<> {
    let initial = name.chars().next().map(|c| c.to_uppercase().to_string());
    Label::new(initial.unwrap_or_default())
        .text_lg()
        .text_color(cx.theme().muted_foreground)
}

#[track_caller]
fn muted(text: impl Into<axlauncher_ui::SharedString>, cx: &App) -> Label {
    Label::new(text)
        .text_sm()
        .text_color(cx.theme().muted_foreground)
}

#[cfg(test)]
#[path = "../../../../tests/frontend/app/src/content_cart/view.rs"]
mod tests;
