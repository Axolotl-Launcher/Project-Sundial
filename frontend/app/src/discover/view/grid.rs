// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use axlauncher_content_render::{
    BLURRED_BACKDROP_OFFSET_X, BLURRED_BACKDROP_OFFSET_Y, BLURRED_BACKDROP_SCALE_X,
    BLURRED_BACKDROP_SCALE_Y, ContentImages, ImageState,
};
use axlauncher_core::desktop::content_catalog::{PAGE_SIZE, ProjectSummary, Provider, SearchScope};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, CatalogMark, Context, DesignIcon, Div, Icon, IntoElement, LoaderMark,
    RenderImage, Window, canvas, card_facts, card_info, card_info_item, card_info_separator,
    card_loader_mark, card_source_mark, card_stat, card_status, card_summary, card_text,
    card_title, cover_fallback, cover_fallback_background, div, h_flex, img, project_badge,
    project_card, project_card_height, project_card_skeleton, project_cover, project_cover_height,
    px,
};

use super::super::instance::InstanceAction;
use super::super::presentation::GRID_GAP;
use super::super::project_labels::{loader_label, primary_name, result_stats};
use super::super::{Discover, provider_label};
use super::results::{Surface, result_id};

const MAX_LOADER_MARKS: usize = 3;

impl Discover {
    pub(super) fn measured_grid(&self, children: Vec<AnyElement>) -> AnyElement {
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

    pub(super) fn render_card(
        &self,
        project: &ProjectSummary,
        images: &ContentImages,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let compact = self.presentation.compact();
        let name = primary_name(project, cx).to_owned();
        let action = self.instance_action(project);
        let picked = matches!(action, Some(InstanceAction::Available { selected: true }));
        let card = project_card(
            result_id("catalog-project-card", project),
            picked,
            self.is_previewed(project),
            window,
            cx,
        );
        let icon = project
            .icon_url
            .as_deref()
            .and_then(|url| images.load(url, window, cx));
        let cover = images.load_state(project.cover_url.as_deref(), window, cx);
        let cover = card_cover(
            result_id("catalog-cover", project),
            &name,
            cover,
            icon.as_ref(),
            images,
            window,
            cx,
        )
        .h(project_cover_height(compact))
        .child(self.card_markers(project, action, cx))
        .children(
            card.action
                .filter(|_| action != Some(InstanceAction::Installed))
                .map(|slot| slot.child(self.result_action(project, Surface::Card, cx))),
        );
        let surface = card
            .surface
            .child(cover)
            .child(project_badge(&name, icon.map(img), compact, cx))
            .child(
                card_text()
                    .child(card_title(name, cx))
                    .child(card_summary(project.summary.clone(), cx))
                    .child(
                        card_facts().children(result_stats(project, cx).into_iter().filter_map(
                            |(icon, value)| value.map(|value| card_stat(icon, value, cx)),
                        )),
                    ),
            );
        let frame = card.frame.h(project_card_height(compact)).child(surface);
        self.result_interactions(frame, project, cx)
    }

    fn card_markers(
        &self,
        project: &ProjectSummary,
        action: Option<InstanceAction>,
        cx: &App,
    ) -> Div {
        let status = self.result_status(project, action, cx);
        let source = visible_source(self.scope, project.source);
        let loaders = visible_loaders(&project.loaders, self.selected_loader());
        h_flex()
            .absolute()
            .left(px(10.))
            .right(px(10.))
            .top(px(10.))
            .gap_1()
            .children(status.map(|text| card_status(text, cx)))
            .child(div().flex_1())
            .children(info_pill(source, loaders, cx))
    }

    pub(super) fn grid_placeholder(&self, cx: &App) -> AnyElement {
        let placeholders = (0..usize::from(PAGE_SIZE))
            .map(|slot| {
                project_card_skeleton(slot, self.presentation.compact(), cx).into_any_element()
            })
            .collect();
        self.measured_grid(placeholders)
    }
}

fn card_cover(
    id: axlauncher_ui::ElementId,
    name: &str,
    cover: ImageState,
    icon: Option<&Arc<RenderImage>>,
    images: &ContentImages,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    use axlauncher_ui::motion::image_reveal;
    let shown = image_reveal(
        (id.clone(), "showcase"),
        matches!(cover, ImageState::Ready(_)),
        window,
        cx,
    );
    if let ImageState::Ready(image) = &cover
        && shown >= 1.
    {
        return project_cover(Some(img(image.clone())), cx);
    }
    let backdrop = if matches!(cover, ImageState::Unavailable) {
        icon.and_then(|image| {
            images.blurred_backdrop(image, cover_fallback_background(cx), window, cx)
        })
    } else {
        None
    };
    let blur = image_reveal((id.clone(), "blur"), backdrop.is_some(), window, cx);
    let glyph = image_reveal((id, "icon"), icon.is_some(), window, cx);
    let backdrop = backdrop.map(|image| {
        let bounds = axlauncher_ui::Bounds::new(
            axlauncher_ui::point(BLURRED_BACKDROP_OFFSET_X, BLURRED_BACKDROP_OFFSET_Y),
            axlauncher_ui::size(BLURRED_BACKDROP_SCALE_X, BLURRED_BACKDROP_SCALE_Y),
        );
        (image, bounds)
    });
    let fallback = cover_fallback(name, icon.cloned().map(img), backdrop, glyph, blur, cx);
    if let ImageState::Ready(image) = cover {
        fallback.child(
            project_cover(Some(img(image)), cx)
                .absolute()
                .inset_0()
                .size_full()
                .opacity(shown),
        )
    } else {
        fallback
    }
}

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

fn visible_source(scope: SearchScope, source: Provider) -> Option<Provider> {
    match scope {
        SearchScope::Only(_) => None,
        SearchScope::Primary | SearchScope::All => Some(source),
    }
}

fn visible_loaders<'a>(loaders: &'a [String], selected: Option<&str>) -> &'a [String] {
    if selected.is_some() { &[] } else { loaders }
}

fn info_pill(source: Option<Provider>, loaders: &[String], cx: &App) -> Option<Div> {
    if source.is_none() && loaders.is_empty() {
        return None;
    }
    let mut pill = card_info();
    if let Some(source) = source {
        let mark = match source {
            Provider::Modrinth => CatalogMark::Modrinth,
            Provider::CurseForge => CatalogMark::CurseForge,
            Provider::BbsMc => CatalogMark::BbsMc,
        };
        pill = pill.child(card_info_item(
            card_source_mark(mark, cx),
            provider_label(source),
        ));
        if !loaders.is_empty() {
            pill = pill.child(card_info_separator());
        }
    }
    for loader in loaders.iter().take(MAX_LOADER_MARKS) {
        let icon = match LoaderMark::for_kind(loader) {
            Some(mark) => card_loader_mark(mark).into_any_element(),
            None => Icon::new(DesignIcon::Layers)
                .size(px(14.))
                .into_any_element(),
        };
        pill = pill.child(card_info_item(icon, loader_label(loader).to_owned()));
    }
    if loaders.len() > MAX_LOADER_MARKS {
        pill = pill.child(format!("+{}", loaders.len() - MAX_LOADER_MARKS));
    }
    Some(pill)
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/discover/view/grid.rs"]
mod tests;
