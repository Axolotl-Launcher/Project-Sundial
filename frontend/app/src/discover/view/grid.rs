// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Search results as a grid of cover cards. The column count follows the
//! measured width, so a floating drawer never reflows the grid.

use std::sync::Arc;

use axlauncher_content_render::{
    BLURRED_BACKDROP_OFFSET_X, BLURRED_BACKDROP_OFFSET_Y, BLURRED_BACKDROP_SCALE_X,
    BLURRED_BACKDROP_SCALE_Y, ContentImages, ImageState,
};
use axlauncher_core::desktop::content_catalog::{PAGE_SIZE, ProjectSummary};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, Context, DesignIcon, Div, IntoElement, MouseButton, ObjectFit, RenderImage,
    Window, canvas, card_action_slot, card_author, card_facts, card_separator, card_stat,
    card_summary, card_text, card_title, cover_fallback, cover_fallback_background, div, img,
    picked_marker, project_badge, project_card, project_card_skeleton, project_cover, relative,
};

use super::super::Discover;
use super::super::instance::InstanceAction;
use super::super::presentation::{CARD_HEIGHT, GRID_GAP};
use super::super::preview::PreviewOrigin;
use super::super::project_labels::{compact_count, primary_name};
use super::results::{Surface, result_id};
use crate::i18n::tr;

impl Discover {
    pub(super) fn render_grid(
        &self,
        projects: &[ProjectSummary],
        images: &ContentImages,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let cards: Vec<_> = projects
            .iter()
            .map(|project| self.render_card(project, images, window, cx))
            .collect();
        self.measured_grid(cards)
    }

    /// A grid whose column count follows the width it measures, so cards and
    /// their loading placeholders share the same columns.
    fn measured_grid(&self, children: Vec<AnyElement>) -> AnyElement {
        let columns = self.presentation.columns();
        let width = self.presentation.width();
        div()
            .relative()
            .w_full()
            .child(
                div()
                    .w_full()
                    .grid()
                    .grid_cols(u16::try_from(columns).unwrap_or(1))
                    .gap(GRID_GAP)
                    .children(children),
            )
            .child(
                // Records the available width; a change redraws with the new column count.
                canvas(
                    move |bounds, window, _| {
                        record_width(&width, bounds.size.width, columns, window)
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h_0(),
            )
            .into_any_element()
    }

    fn render_card(
        &self,
        project: &ProjectSummary,
        images: &ContentImages,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let name = primary_name(project, cx).to_owned();
        let picked = matches!(
            self.instance_action(project),
            Some(InstanceAction::Available { selected: true })
        );
        let icon = project
            .icon_url
            .as_deref()
            .and_then(|url| images.load(url, window, cx));
        let cover = images.load_state(project.cover_url.as_deref(), window, cx);
        let cover = card_cover(cover, icon.as_ref(), images, window, cx);
        let origin = PreviewOrigin::of(project, name.clone());
        project_card(
            result_id("catalog-project-card", project),
            picked,
            self.is_previewed(project),
            cx,
        )
        .h(CARD_HEIGHT)
        .on_mouse_down(MouseButton::Left, cx.listener(Self::keep_preview))
        .on_click(cx.listener(move |view, _, window, cx| {
            view.open_preview(origin.clone(), window, cx);
        }))
        .child(cover)
        .child(project_badge(picked, icon.map(img), cx))
        .children(picked.then(|| picked_marker(tr(cx, "discover.picked"), cx)))
        .child(card_action_slot().child(self.result_action(project, Surface::Card, cx)))
        .child(
            card_text()
                .child(card_title(name, cx))
                .child(card_facts_line(project, cx))
                .when(!project.summary.is_empty(), |text| {
                    text.child(card_summary(project.summary.clone(), cx))
                }),
        )
        .into_any_element()
    }

    /// Card-shaped placeholders in the same measured columns as the results.
    pub(super) fn grid_placeholder(&self, cx: &App) -> AnyElement {
        let placeholders = (0..usize::from(PAGE_SIZE))
            .map(|slot| {
                project_card_skeleton(slot, cx)
                    .h(CARD_HEIGHT)
                    .into_any_element()
            })
            .collect();
        self.measured_grid(placeholders)
    }
}

fn card_cover(
    cover: ImageState,
    icon: Option<&Arc<RenderImage>>,
    images: &ContentImages,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let backdrop = match cover {
        ImageState::Ready(image) => return project_cover(Some(img(image)), cx),
        ImageState::Loading => None,
        ImageState::Unavailable => icon
            .and_then(|image| {
                images.blurred_backdrop(image, cover_fallback_background(cx), window, cx)
            })
            .map(blurred_backdrop),
    };
    project_cover(None, cx).child(cover_fallback(icon.cloned().map(img), backdrop, cx))
}

/// Keep the gutter outside the clip and center-crop the interior as columns reflow.
fn blurred_backdrop(raster: Arc<RenderImage>) -> AnyElement {
    img(raster)
        .absolute()
        .top(relative(BLURRED_BACKDROP_OFFSET_Y))
        .left(relative(BLURRED_BACKDROP_OFFSET_X))
        .w(relative(BLURRED_BACKDROP_SCALE_X))
        .h(relative(BLURRED_BACKDROP_SCALE_Y))
        .object_fit(ObjectFit::Cover)
        .into_any_element()
}

/// Stores the measured results width and redraws when it changes the column count.
fn record_width(
    width: &std::cell::Cell<axlauncher_ui::Pixels>,
    measured: axlauncher_ui::Pixels,
    columns: usize,
    window: &mut Window,
) {
    if width.replace(measured) == measured {
        return;
    }
    if super::super::presentation::grid_columns(measured) != columns {
        window.refresh();
    }
}

/// The author, downloads and popularity under a card's title. A missing
/// statistic is left out rather than shown as zero.
fn card_facts_line(project: &ProjectSummary, cx: &App) -> impl IntoElement + use<> {
    let stats: Vec<_> = [
        project.downloads.map(|count| (DesignIcon::Download, count)),
        project.follows.map(|count| (DesignIcon::Heart, count)),
    ]
    .into_iter()
    .flatten()
    .map(|(icon, count)| card_stat(icon, compact_count(count), cx))
    .collect();
    let author = project.author.clone();
    card_facts()
        .when_some(author.clone(), |line, author| {
            line.child(card_author(author, cx))
        })
        .when(author.is_some() && !stats.is_empty(), |line| {
            line.child(card_separator(cx))
        })
        .children(stats)
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/discover/view/grid.rs"]
mod tests;
