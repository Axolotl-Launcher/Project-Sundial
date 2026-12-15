// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, ButtonVariants, CAPSULE_BOTTOM, CAPSULE_HEIGHT, Context,
    Disableable, ElementId, Focusable, IntoElement, KeyDownEvent, Label, Render, ScrollableElement,
    Sizable, Skeleton, Window, div, h_flex, motion, px, relative, v_flex,
};

use axlauncher_content_render::ContentImages;
use axlauncher_core::desktop::content_catalog::{
    LocalSuggestion, ProjectSummary, Provider, SourceStatus,
};

use crate::i18n::interpolate;

use super::pagination::{Pages, SearchBatch};
use super::presentation::ResultLayout;
use super::preview::{PageChange, PreviewOrigin};
use super::toolbar::PAGE_INSET;
use super::{Discover, Output, ProjectOutput, provider_label, tr};

#[path = "view/bbsmc_download.rs"]
mod bbsmc_download;
#[path = "view/download_dialog.rs"]
mod download_dialog;
#[path = "view/drawer.rs"]
mod drawer;
#[path = "view/grid.rs"]
mod grid;
#[path = "view/loading.rs"]
mod loading;
#[path = "view/manual_download.rs"]
mod manual_download;
#[path = "view/modpacks.rs"]
mod modpacks;
#[path = "view/pager.rs"]
mod pager;
#[path = "view/profile.rs"]
mod profile;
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
        let pages = self.render_pager(window, cx);
        let viewport = div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(self.render_catalog(reserve, window, cx))
            .children(capsule);
        let content = v_flex()
            .relative()
            .size_full()
            .child(viewport)
            .children(pages)
            .children(self.render_drawer(window, cx));
        let exit = self.pending_page.map(|change| match change {
            PageChange::Expand => motion::PageSlide::Forward,
            PageChange::Back | PageChange::Drawer => motion::PageSlide::Back,
        });
        let key = ("discover-page", usize::from(self.stashed.is_some()));
        let (content, finished) = motion::exit_page(content, key, exit, window, cx);
        if finished {
            cx.defer_in(window, Self::finish_page_change);
        }
        div()
            .id("discover")
            .key_context("Discover")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .relative()
            .size_full()
            .min_h_0()
            .overflow_hidden()
            .child(content)
            .when(exit.is_some(), |page| {
                page.child(div().absolute().inset_0().occlude())
            })
            .children(self.render_checkout(window, cx))
    }
}

impl Discover {
    pub(crate) fn project_trail(
        &self,
        cx: &axlauncher_ui::App,
    ) -> Option<(Option<super::InstanceId>, String)> {
        let stash = self.stashed.as_ref()?;
        let instance = match stash.origin {
            super::preview::ProjectOrigin::InstanceContent(id) => Some(id),
            _ => None,
        };
        let name = match (&self.output, &stash.origin) {
            (Some(Output::Project(details)), _) => {
                super::project_labels::primary_name(&details.project, cx).to_owned()
            }
            (_, super::preview::ProjectOrigin::Preview(origin)) => origin.name.clone(),
            _ => crate::i18n::tr(cx, "navigation.project").to_owned(),
        };
        Some((instance, name))
    }

    pub(crate) fn back_from_project(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.stashed.is_some() && self.pending_page.is_none() && !self.checkout_open() {
            self.change_page(PageChange::Back, window, cx);
        }
    }

    fn change_page(&mut self, page: PageChange, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.pending_page = Some(page);
        if cx.reduce_motion() {
            self.finish_page_change(window, cx);
        }
        cx.notify();
    }

    fn finish_page_change(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        match self.pending_page.take() {
            Some(PageChange::Expand) => self.expand_preview(window, cx),
            Some(PageChange::Drawer) => self.leave_full_page(true, window, cx),
            Some(PageChange::Back) => self.leave_full_page(false, window, cx),
            None => return,
        }
        cx.notify();
    }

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
                self.change_page(PageChange::Drawer, window, cx);
                true
            }
            "escape" if previewing => {
                self.close_preview(cx);
                window.focus(&self.focus, cx);
                true
            }
            "/" if self.stashed.is_none() && !typing && !keystroke.modifiers.modified() => {
                window.focus(&self.input.read(cx).focus_handle(cx), cx);
                true
            }
            "up" | "down" if previewing && !typing => {
                self.step_preview(keystroke.key == "down", window, cx);
                true
            }
            "enter" if previewing && keystroke.modifiers.secondary(cx) => {
                self.change_page(PageChange::Expand, window, cx);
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
            .children(self.error.as_ref().map(|error| error_label(error, cx)));
        let full_page = self.stashed.is_some();
        let scroll = self.catalog_scroll();
        let content = v_flex()
            .id(if full_page {
                "discover-project-scroll"
            } else {
                "discover-results"
            })
            .size_full()
            .overflow_y_scroll()
            .track_scroll(scroll)
            .on_click(cx.listener(|view, _, window, cx| window.focus(&view.focus, cx)))
            .child(notices)
            .children(self.result_surface(window, cx))
            .when(reserve_capsule, |column| {
                column.child(
                    div()
                        .flex_shrink_0()
                        .h(CAPSULE_HEIGHT + CAPSULE_BOTTOM + CAPSULE_CLEARANCE),
                )
            });
        let page = v_flex()
            .size_full()
            .min_w_0()
            .when(!full_page, |page| {
                page.child(self.render_controls(window, cx))
                    .child(self.render_results_bar(cx))
            })
            .when(full_page, |page| page.pt_4())
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(content)
                    .vertical_scrollbar(scroll),
            );
        motion::drill_in(page, "discover-project", full_page)
    }

    fn has_notices(&self) -> bool {
        !self.suggestions.is_empty() || self.error.is_some()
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

    fn render_results(
        &self,
        projects: &[ProjectSummary],
        images: &ContentImages,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        if projects.is_empty() {
            return div().into_any_element();
        }
        let layout = self.presentation.layout();
        match layout {
            ResultLayout::Grid => self.render_grid(projects, images, window, cx),
            ResultLayout::List => self.render_list(projects, images, window, cx),
        }
    }

    fn render_search_output(
        &self,
        pages: &Pages<SearchBatch>,
        images: &ContentImages,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let projects = pages.projects();
        let sources = pages.sources();
        let notices: Vec<_> = sources
            .iter()
            .filter_map(|(provider, status)| Self::source_notice(*provider, status, cx))
            .collect();
        let empty = (projects.is_empty()
            && (sources.is_empty()
                || sources
                    .iter()
                    .any(|(_, status)| *status == SourceStatus::Ok)))
        .then(|| muted(tr(cx, "discover.no-projects"), cx));
        let notes = v_flex()
            .px(PAGE_INSET)
            .gap_2()
            .when(!notices.is_empty() || projects.is_empty(), |notes| {
                notes.pb_3()
            })
            .children((!notices.is_empty()).then(|| self.retry_search(cx)))
            .children(notices)
            .children(empty);
        let results = self.render_results(projects, images, window, cx);
        motion::slide_section(
            v_flex().w_full().child(notes).child(results).pb_4(),
            "catalog-page",
            pages.number(),
        )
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
                    .on_click(cx.listener(|view, _, window, cx| view.retry_listing(window, cx))),
            )
            .into_any_element()
    }
}

fn skeleton_line(id: &'static str, width: f32, cx: &App) -> impl IntoElement + use<> {
    div().id(id).w(relative(width)).child(
        Skeleton::new()
            .h_3()
            .rounded_md()
            .bg(cx.theme().secondary_hover),
    )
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
