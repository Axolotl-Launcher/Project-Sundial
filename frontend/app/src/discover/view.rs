// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::kit::base::ElementExt as _;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, CAPSULE_BOTTOM, CAPSULE_HEIGHT, Context, Disableable,
    ElementId, Focusable, IntoElement, KeyDownEvent, Label, PageLayout, Render, Sizable, Window,
    div, h_flex, motion, page_scroll, px, v_flex,
};

use axlauncher_content_render::ContentImages;
use axlauncher_core::desktop::content_catalog::{ProjectSummary, Provider, SourceStatus};

use crate::i18n::interpolate;

use super::pagination::{Pages, SearchBatch};
use super::presentation::ResultLayout;
use super::preview::PageChange;
use super::{Discover, Output, ProjectOutput, provider_label, tr};

#[path = "view/bbsmc_download.rs"]
mod bbsmc_download;
#[path = "view/download_dialog.rs"]
mod download_dialog;
#[path = "view/drawer.rs"]
mod drawer;
#[path = "view/grid.rs"]
mod grid;
#[path = "view/results/list.rs"]
mod list;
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

const CAPSULE_CLEARANCE: axlauncher_ui::Pixels = px(17.);

fn result_slot(
    height: axlauncher_ui::Pixels,
    visible: axlauncher_ui::Entity<bool>,
) -> axlauncher_ui::Div {
    div()
        .relative()
        .min_w_0()
        .h(height)
        .flex_shrink_0()
        .on_prepaint(move |bounds, window, cx| {
            let near = bounds.intersects(&window.content_mask().bounds.dilate(height));
            if near == *visible.read(cx) {
                return;
            }
            visible.update(cx, |state, cx| {
                *state = near;
                cx.notify();
            });
        })
}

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
        if axlauncher_ui::mode::reduced_motion(cx) {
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

    fn render_catalog(
        &self,
        reserve_capsule: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let full_page = self.stashed.is_some();
        let scroll = self.catalog_scroll();
        let body = PageLayout::new(window, cx)
            .body()
            .when_some(self.error.as_ref(), |body, error| {
                body.child(div().pb_3().child(error_label(error, cx)))
            })
            .children(self.result_surface(window, cx));
        let scroll_id = if full_page {
            "discover-project-scroll"
        } else {
            "discover-results"
        };
        let content = body
            .id("discover-catalog")
            .on_click(cx.listener(|view, _, window, cx| window.focus(&view.focus, cx)))
            .when(reserve_capsule, |column| {
                column.child(
                    div()
                        .flex_shrink_0()
                        .h(CAPSULE_HEIGHT + CAPSULE_BOTTOM + CAPSULE_CLEARANCE),
                )
            });
        let results = page_scroll(scroll_id, v_flex().child(content)).track_scroll(scroll);
        let results = if !full_page && self.presentation.layout() == ResultLayout::List {
            list::list_viewport(results, PageLayout::new(window, cx).inset(), cx).into_any_element()
        } else {
            results.into_any_element()
        };
        let page = v_flex()
            .size_full()
            .min_w_0()
            .when(!full_page, |page| {
                let colors = axlauncher_ui::DiscoverColors::current(cx);
                page.when(!cx.theme().is_dark(), |page| page.bg(colors.background))
                    .rounded(axlauncher_ui::PAGE_RADIUS)
                    .text_color(colors.title)
                    .child(self.render_controls(window, cx))
            })
            .when(full_page, |page| page.pt_4())
            .child(results);
        motion::drill_in(page, "discover-project", full_page)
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
        let height = match layout {
            ResultLayout::Grid => axlauncher_ui::project_card_height(self.presentation.compact()),
            ResultLayout::List => self.presentation.row_height(),
        };
        let items = projects
            .iter()
            .enumerate()
            .map(|(index, project)| {
                let visible = window.use_keyed_state(("catalog-slot", index), cx, |_, _| true);
                let position = (index, projects.len());
                let content = (*visible.read(cx)).then(|| match layout {
                    ResultLayout::Grid => self.render_card(project, images, window, cx),
                    ResultLayout::List => self.render_row(position, project, images, window, cx),
                });
                result_slot(height, visible)
                    .children(content)
                    .into_any_element()
            })
            .collect();
        match layout {
            ResultLayout::Grid => self.measured_grid(items),
            ResultLayout::List => list::list_surface(items, cx),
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
        let retry = (!notices.is_empty()).then(|| {
            h_flex().child(
                Button::new("catalog-retry-search")
                    .small()
                    .outline()
                    .label(tr(cx, "discover.retry"))
                    .disabled(self.request.is_some())
                    .on_click(cx.listener(|view, _, window, cx| view.retry_listing(window, cx))),
            )
        });
        let notes = v_flex()
            .gap_2()
            .when(!notices.is_empty(), |notes| notes.pt_1())
            .when(!notices.is_empty() || projects.is_empty(), |notes| {
                notes.pb_3()
            })
            .children(retry)
            .children(notices)
            .children(empty);
        let results = self.render_results(projects, images, window, cx);
        motion::slide_section(
            v_flex().w_full().child(notes).child(results),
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
}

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
