// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, ButtonVariants, CAPSULE_BOTTOM, CAPSULE_HEIGHT, Context,
    DesignIcon, Disableable, ElementId, Focusable, IconName, IntoElement, KeyDownEvent, Label,
    Render, ScrollableElement, Sizable, Window, div, h_flex, px, secondary_button, v_flex,
};

use axlauncher_content_render::ContentImages;
use axlauncher_core::desktop::content_catalog::{
    LocalSuggestion, Page, ProjectSummary, Provider, SourceStatus,
};

use crate::i18n::interpolate;

use super::preview::PreviewOrigin;
use super::toolbar::PAGE_INSET;
use super::{Discover, Output, PageCursor, ProjectOutput, provider_label, tr};

#[path = "view/bbsmc_download.rs"]
mod bbsmc_download;
#[path = "view/download_dialog.rs"]
mod download_dialog;
#[path = "view/drawer.rs"]
mod drawer;
pub(super) use drawer::release_card_parts;
#[path = "view/grid.rs"]
mod grid;
#[path = "view/modpacks.rs"]
mod modpacks;
#[path = "view/project.rs"]
mod project;
#[path = "view/project_sources.rs"]
mod project_sources;
#[path = "view/results.rs"]
mod results;
#[path = "view/versions.rs"]
mod versions;
#[cfg(test)]
use versions::file_id;

/// Space between the last result and the capsule once scrolled to the end.
const CAPSULE_CLEARANCE: axlauncher_ui::Pixels = px(17.);

impl Render for Discover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let capsule = self.render_capsule(window, cx);
        let reserve = capsule.is_some();
        let drawer = self.render_drawer(window, cx);
        let checkout = self.render_checkout(cx);
        div()
            .id("discover")
            .key_context("Discover")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .relative()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            .child(self.render_catalog(reserve, window, cx))
            .children(capsule)
            .children(drawer)
            .children(checkout)
    }
}

impl Discover {
    /// Keyboard shortcuts for the results, preview and full page. Text fields
    /// keep their own keys; only Escape reaches past them.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        let keystroke = &event.keystroke;
        let typing = self.input.read(cx).focus_handle(cx).is_focused(window);
        let previewing = self
            .preview
            .as_ref()
            .is_some_and(|preview| !preview.closing);
        let handled = match keystroke.key.as_str() {
            "escape" if self.checkout_open() => {
                self.close_checkout(cx);
                true
            }
            "escape" if self.stashed.is_some() => {
                self.leave_full_page(true, window, cx);
                true
            }
            "escape" if previewing => {
                self.close_preview(cx);
                window.focus(&self.focus, cx);
                true
            }
            "/" if !typing && !keystroke.modifiers.modified() => {
                window.focus(&self.input.read(cx).focus_handle(cx), cx);
                true
            }
            "up" | "down" if previewing && !typing => {
                self.step_preview(keystroke.key == "down", window, cx);
                true
            }
            "enter" if previewing && keystroke.modifiers.secondary(cx) => {
                self.expand_preview(window, cx);
                true
            }
            _ => false,
        };
        if handled {
            cx.stop_propagation();
        }
    }

    /// The header, the results bar and the scrolling results column.
    fn render_catalog(
        &self,
        reserve_capsule: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let notices = v_flex()
            .px(PAGE_INSET)
            .gap_2()
            .when(self.has_notices(), |notices| notices.pb_3())
            .children(self.suggestion_list(cx))
            .children(self.download.label(cx))
            .children(self.error.as_ref().map(|error| error_label(error, cx)))
            .when(self.request.is_some(), |view| {
                view.child(muted(tr(cx, "discover.loading"), cx))
            });
        let full_page = self.stashed.is_some();
        let scroll = self.presentation.scroll().clone();
        let content = v_flex()
            .id("discover-results")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .on_click(cx.listener(|view, _, window, cx| window.focus(&view.focus, cx)))
            .child(notices)
            .children(
                self.output
                    .as_ref()
                    .map(|result| self.render_output(result, window, cx)),
            )
            .children(self.loading_placeholder(cx))
            .when(reserve_capsule, |column| {
                column.child(
                    div()
                        .flex_shrink_0()
                        .h(CAPSULE_HEIGHT + CAPSULE_BOTTOM + CAPSULE_CLEARANCE),
                )
            });
        v_flex()
            .size_full()
            .min_w_0()
            .when(!full_page, |page| {
                page.child(self.render_controls(cx))
                    .child(self.render_results_bar(cx))
            })
            .when(full_page, |page| page.child(self.render_full_page_bar(cx)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(content)
                    .vertical_scrollbar(&scroll),
            )
    }

    fn render_full_page_bar(&self, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        h_flex()
            .w_full()
            .flex_shrink_0()
            .px(PAGE_INSET)
            .py_3()
            .gap_2()
            .child(
                secondary_button("discover-back-to-results", false, cx)
                    .icon(IconName::ArrowLeft)
                    .label(tr(cx, "discover.back-to-results"))
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.leave_full_page(false, window, cx);
                    })),
            )
            .child(
                Button::new("discover-back-to-drawer")
                    .ghost()
                    .icon(DesignIcon::PanelRight)
                    .label(tr(cx, "discover.back-to-drawer"))
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.leave_full_page(true, window, cx);
                    })),
            )
    }

    fn has_notices(&self) -> bool {
        !self.suggestions.is_empty()
            || self.download.is_busy()
            || self.error.is_some()
            || self.request.is_some()
    }

    fn suggestion_list(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        if self.suggestions.is_empty() {
            return None;
        }
        let buttons = self
            .suggestions
            .iter()
            .map(|suggestion| Self::suggestion_button(suggestion, cx));
        Some(v_flex().gap_1().children(buttons).into_any_element())
    }

    fn suggestion_button(suggestion: &LocalSuggestion, cx: &Context<'_, Self>) -> Button {
        let origin = PreviewOrigin {
            source: suggestion.provider,
            id: suggestion.project_id.clone(),
            name: suggestion.name.clone(),
            summary: None,
        };
        Button::new(ElementId::Name(
            format!(
                "discover-suggest-{}-{}",
                provider_label(origin.source),
                origin.id
            )
            .into(),
        ))
        .ghost()
        .small()
        .label(suggestion.name.clone())
        .on_click(cx.listener(move |view, _, window, cx| {
            view.suggestions.clear();
            view.open_preview(origin.clone(), window, cx);
        }))
    }

    fn render_output(
        &self,
        result: &Output,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        match result {
            Output::Search {
                page,
                sources,
                images,
                paged,
                ..
            } => self.render_search_output(page, sources, images, *paged, window, cx),
            Output::Project(project) => div()
                .px(PAGE_INSET)
                .py_4()
                .child(self.render_project(project, cx))
                .into_any_element(),
            Output::Matches { provider, versions } => div()
                .px(PAGE_INSET)
                .py_4()
                .child(self.render_versions(versions, Some(*provider), cx))
                .into_any_element(),
        }
    }

    fn render_search_output(
        &self,
        page: &Page<ProjectSummary>,
        sources: &[(Provider, SourceStatus)],
        images: &ContentImages,
        paged: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let notices: Vec<_> = sources
            .iter()
            .filter_map(|(provider, status)| Self::source_notice(*provider, status, cx))
            .collect();
        let empty = (page.items.is_empty()
            && (sources.is_empty()
                || sources
                    .iter()
                    .any(|(_, status)| *status == SourceStatus::Ok)))
        .then(|| muted(tr(cx, "discover.no-projects"), cx));
        let notes = v_flex()
            .px(PAGE_INSET)
            .gap_2()
            .when(!notices.is_empty() || page.items.is_empty(), |notes| {
                notes.pb_3()
            })
            .children((!notices.is_empty()).then(|| self.retry_search(cx)))
            .children(notices)
            .children(empty);
        let pagination = self
            .render_pagination(paged, page.next.clone(), cx)
            .map(|pages| div().px(PAGE_INSET).py_4().child(pages));
        v_flex()
            .w_full()
            .child(notes)
            .child(self.render_results(&page.items, images, window, cx))
            .children(pagination)
            .into_any_element()
    }

    fn source_notice(provider: Provider, status: &SourceStatus, cx: &App) -> Option<Label> {
        let source = provider_label(provider);
        let (key, reason) = match status {
            SourceStatus::Ok => return None,
            SourceStatus::Failed(reason) => ("discover.source-failed", reason.as_str()),
            SourceStatus::Skipped(_) => ("discover.source-skipped-key", ""),
        };
        Some(
            muted(
                interpolate(tr(cx, key), &[("source", source), ("reason", reason)]),
                cx,
            )
            .id((ElementId::from("discover-source-notice"), source)),
        )
    }

    fn retry_search(&self, cx: &Context<'_, Self>) -> AnyElement {
        h_flex()
            .child(
                Button::new("catalog-retry-search")
                    .small()
                    .outline()
                    .label(tr(cx, "discover.retry"))
                    .disabled(self.request.is_some())
                    .on_click(cx.listener(|view, _, window, cx| view.page(None, window, cx))),
            )
            .into_any_element()
    }

    fn render_pagination(
        &self,
        paged: bool,
        next: Option<PageCursor>,
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        if !paged && next.is_none() {
            return None;
        }
        let loading = self.request.is_some();
        Some(
            h_flex()
                .gap_2()
                .when(paged, |row| {
                    row.child(
                        Button::new("catalog-first-page")
                            .outline()
                            .small()
                            .label(tr(cx, "discover.first-page"))
                            .disabled(loading)
                            .on_click(
                                cx.listener(|view, _, window, cx| view.page(None, window, cx)),
                            ),
                    )
                })
                .when_some(next, |row, cursor| {
                    row.child(Self::next_page_button(cursor, loading, cx))
                })
                .into_any_element(),
        )
    }

    fn next_page_button(cursor: PageCursor, loading: bool, cx: &Context<'_, Self>) -> Button {
        Button::new("catalog-next-page")
            .outline()
            .small()
            .label(tr(cx, "discover.next-page"))
            .disabled(loading)
            .on_click(
                cx.listener(move |view, _, window, cx| view.page(Some(cursor.clone()), window, cx)),
            )
    }
}

// Labels derive their default accessibility ID from the caller's location.
#[track_caller]
fn muted(text: impl Into<axlauncher_ui::SharedString>, cx: &App) -> Label {
    Label::new(text)
        .text_sm()
        .text_color(cx.theme().muted_foreground)
}

#[track_caller]
fn error_label(error: &str, cx: &App) -> Label {
    Label::new(error.to_owned())
        .text_sm()
        .text_color(cx.theme().danger)
}

#[cfg(test)]
#[path = "../../../../tests/frontend/app/src/discover/view.rs"]
mod tests;
