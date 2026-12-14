// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Search results as a grid of cover cards. The column count follows the
//! measured width, so a floating drawer never reflows the grid.

use axlauncher_content_render::ContentImages;
use axlauncher_core::desktop::content_catalog::ProjectSummary;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DesignIcon, IntoElement, MouseButton, ObjectFit, Window,
    canvas, card_action_slot, card_author, card_facts, card_separator, card_stat, card_summary,
    card_text, card_title, cover_fallback, div, img, picked_marker, project_badge, project_card,
    project_cover,
};

use super::super::Discover;
use super::super::instance::InstanceAction;
use super::super::presentation::{CARD_HEIGHT, GRID_GAP};
use super::super::preview::PreviewOrigin;
use super::super::project_icon::icon_image;
use super::super::project_labels::{compact_count, primary_name};
use super::super::toolbar::PAGE_INSET;
use super::results::{Surface, result_id};
use crate::i18n::tr;

/// Rows of card placeholders shown while the first page loads.
const PLACEHOLDER_ROWS: usize = 2;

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
            .px(PAGE_INSET)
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
                .left(PAGE_INSET)
                .right(PAGE_INSET)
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
        let icon = icon_image(project.icon_url.as_deref(), images, window, cx);
        let cover = match project
            .cover_url
            .as_deref()
            .and_then(|url| images.load(url, window, cx))
        {
            Some(image) => img(image)
                .size_full()
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            None => cover_fallback(
                icon_image(project.icon_url.as_deref(), images, window, cx),
                cx,
            )
            .into_any_element(),
        };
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
        .child(project_cover(cx).child(cover))
        .child(project_badge(picked, cx).child(icon))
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

    /// Card-shaped placeholders while the first page loads.
    pub(super) fn loading_placeholder(&self, cx: &App) -> Option<AnyElement> {
        if self.request.is_none() || self.output.is_some() || self.stashed.is_some() {
            return None;
        }
        let fill = cx.theme().secondary;
        let placeholders = (0..self.presentation.columns() * PLACEHOLDER_ROWS)
            .map(|_| {
                axlauncher_ui::Skeleton::new()
                    .h(CARD_HEIGHT)
                    .rounded_xl()
                    .bg(fill)
                    .into_any_element()
            })
            .collect();
        Some(self.measured_grid(placeholders))
    }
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
