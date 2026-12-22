// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The floating project preview and its catalog metadata.

use axlauncher_core::desktop::content_catalog::ProjectSummary;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DRAWER_INSET, DesignIcon, Disableable, ElementId,
    IconName, IntoElement, TagKind, Window, div, drawer_body, drawer_cover, drawer_header,
    drawer_header_rule, drawer_icon, drawer_icon_button, drawer_name, drawer_rule, drawer_summary,
    h_flex, img, motion, page_scroll, preview_drawer, secondary_button, tag, v_flex,
};

use super::super::preview::{PageChange, Preview, PreviewDetails};
use super::super::project_labels::{category_labels, compact_count, primary_name};
use super::super::{Discover, provider_label};
use super::error_label;
use crate::i18n::{interpolate, tr};

#[path = "drawer/footer.rs"]
mod footer;

/// How far the drawer travels while it slides in or out.
const DRAWER_TRAVEL: axlauncher_ui::Pixels = axlauncher_ui::px(56.);

impl Discover {
    pub(super) fn render_drawer(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        let preview = self.preview.as_ref()?;
        let Some(progress) =
            motion::surface_progress("discover-drawer", !preview.closing, window, cx)
        else {
            cx.defer_in(window, |view, _, cx| view.drop_closed_preview(cx));
            return None;
        };
        let project = preview_project(preview);
        let position = self.preview_position();
        let content_key = format!(
            "discover-drawer-content:{}:{}",
            provider_label(preview.origin.source),
            preview.origin.id
        );
        let scroll = page_scroll(
            (ElementId::from("discover-drawer-scroll"), content_key),
            self.drawer_content(preview, project, window, cx),
        )
        .track_scroll(&preview.origin.scroll)
        .without_scrollbar();
        let body = div()
            .size_full()
            .child(scroll)
            .when_some(position, |body, index| {
                motion::slide_preview(body, index, window, cx)
            });
        let drawer = preview_drawer(cx)
            .id("discover-drawer")
            .right(DRAWER_INSET - DRAWER_TRAVEL * (1. - progress))
            .opacity(progress)
            .occlude()
            .on_mouse_down_out(cx.listener(|_, _, window, cx| {
                // Results register their press after this capture-phase check.
                cx.defer_in(window, |view, _, cx| view.dismiss_outside(cx));
            }))
            .child(self.drawer_top(preview, position, cx))
            .child(div().flex_1().min_h_0().overflow_hidden().child(body))
            .children(preview.picking.then(|| self.drawer_picker(project, cx)))
            .child(self.drawer_bottom(preview, project, cx));
        Some(drawer.into_any_element())
    }

    fn drawer_top(
        &self,
        preview: &Preview,
        position: Option<usize>,
        cx: &Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let total = self.result_projects().len();
        let counter = position.map(|index| format!("{} / {total}", index + 1));
        let first = position.is_none_or(|index| index == 0);
        let last = position.is_none_or(|index| index + 1 >= total);
        let kind = preview_project(preview)
            .and_then(|project| project.kinds.first().copied())
            .unwrap_or_else(|| self.kind(cx));
        drawer_header()
            .child(Self::drawer_leading_actions(cx))
            .child(drawer_header_rule(cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(interpolate(
                        tr(cx, "discover.preview.title"),
                        &[("kind", super::super::project_labels::kind_label(kind, cx))],
                    )),
            )
            .children(counter.map(|counter| {
                div()
                    .flex_shrink_0()
                    .px_2()
                    .text_xs()
                    .font_weight(axlauncher_ui::FontWeight::SEMIBOLD)
                    .text_color(cx.theme().muted_foreground)
                    .child(counter)
            }))
            .child(Self::drawer_paging(first, last, cx))
    }

    /// Close and open-as-full-page, at the start of the header.
    fn drawer_leading_actions(cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        h_flex()
            .gap_1()
            .child(
                drawer_icon_button(
                    "discover-drawer-close",
                    DesignIcon::ChevronsRight,
                    tr(cx, "discover.preview.close"),
                    cx,
                )
                .on_click(cx.listener(|view, _, _, cx| view.close_preview(cx))),
            )
            .child(
                drawer_icon_button(
                    "discover-drawer-expand",
                    DesignIcon::MoveDiagonal,
                    tr(cx, "discover.preview.expand"),
                    cx,
                )
                .on_click(cx.listener(|view, _, window, cx| {
                    view.change_page(PageChange::Expand, window, cx)
                })),
            )
    }

    /// Previous and next result, at the end of the header.
    fn drawer_paging(first: bool, last: bool, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        h_flex()
            .gap_1()
            .child(
                drawer_icon_button(
                    "discover-drawer-previous",
                    IconName::ChevronUp,
                    tr(cx, "discover.preview.previous"),
                    cx,
                )
                .disabled(first)
                .on_click(cx.listener(|view, _, window, cx| view.step_preview(false, window, cx))),
            )
            .child(
                drawer_icon_button(
                    "discover-drawer-next",
                    IconName::ChevronDown,
                    tr(cx, "discover.preview.next"),
                    cx,
                )
                .disabled(last)
                .on_click(cx.listener(|view, _, window, cx| view.step_preview(true, window, cx))),
            )
    }

    fn drawer_content(
        &self,
        preview: &Preview,
        project: Option<&ProjectSummary>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> axlauncher_ui::Div {
        let icon = project
            .and_then(|project| project.icon_url.as_deref())
            .and_then(|url| self.images.load(url, window, cx))
            .map(img);
        let cover_url = project.and_then(|project| project.cover_url.as_deref());
        let cover = cover_url
            .and_then(|url| self.images.load(url, window, cx))
            .map(img);
        let icon = drawer_icon(icon, cx).when(cover_url.is_none(), |icon| icon.mt_0().ml_0());
        let name = project.map_or_else(
            || preview.origin.name.clone(),
            |project| primary_name(project, cx).to_owned(),
        );
        drawer_body()
            .child(
                v_flex()
                    .w_full()
                    .when(cover_url.is_some(), |art| {
                        art.child(drawer_cover(cover, cx))
                    })
                    .child(
                        h_flex()
                            .w_full()
                            .items_end()
                            .justify_between()
                            .child(icon)
                            .children(project.map(|project| drawer_stats(project, cx))),
                    ),
            )
            .child(
                v_flex()
                    .gap_2()
                    .child(drawer_name(name, cx))
                    .children(project.map(|project| drawer_byline(project, cx))),
            )
            .children(
                project
                    .filter(|project| !project.summary.is_empty())
                    .map(|project| drawer_summary(project.summary.clone(), cx)),
            )
            .child(drawer_rule(cx))
            .child(self.drawer_profile(preview, window, cx))
    }

    fn drawer_profile(
        &self,
        preview: &Preview,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let content = match &preview.details {
            PreviewDetails::Loading => None,
            PreviewDetails::Ready(details) => {
                Some(self.project_profile(details, window, cx).into_any_element())
            }
            PreviewDetails::Failed(error) => Some(
                v_flex()
                    .gap_2()
                    .items_start()
                    .child(error_label(error, cx))
                    .child(
                        secondary_button("discover-drawer-retry", false, cx)
                            .label(tr(cx, "discover.retry"))
                            .on_click(
                                cx.listener(|view, _, window, cx| view.retry_preview(window, cx)),
                            ),
                    )
                    .into_any_element(),
            ),
        };
        motion::loading_swap("drawer-profile", content, window, cx, |cx| {
            super::profile::profile_placeholder(cx).into_any_element()
        })
    }
}

fn preview_project(preview: &Preview) -> Option<&ProjectSummary> {
    match &preview.details {
        PreviewDetails::Ready(details) => Some(&details.project),
        PreviewDetails::Loading | PreviewDetails::Failed(_) => preview.origin.summary.as_ref(),
    }
}

fn drawer_stats(project: &ProjectSummary, cx: &App) -> impl IntoElement + use<> {
    h_flex()
        .gap_5()
        .pb_1()
        .pr_2()
        .children(
            project.downloads.map(|count| {
                axlauncher_ui::card_stat(DesignIcon::Download, compact_count(count), cx)
            }),
        )
        .children(
            project
                .follows
                .map(|count| axlauncher_ui::card_stat(DesignIcon::Heart, compact_count(count), cx)),
        )
}

/// The source, author and leading category under the drawer title.
fn drawer_byline(project: &ProjectSummary, cx: &App) -> impl IntoElement + use<> {
    let sources = std::iter::once(project.source)
        .chain(project.counterpart.as_ref().map(|(source, _)| *source))
        .map(|source| {
            let label = provider_label(source);
            tag(
                (ElementId::from("discover-drawer-source"), label),
                TagKind::Source,
                label,
                cx,
            )
        });
    h_flex()
        .flex_wrap()
        .gap_2()
        .children(sources)
        .children(project.author.clone().map(|author| {
            div()
                .text_sm()
                .font_weight(axlauncher_ui::FontWeight::MEDIUM)
                .text_color(cx.theme().muted_foreground)
                .child(author)
        }))
        .children(
            category_labels(&project.categories, cx)
                .into_iter()
                .next()
                .map(|label| tag("discover-drawer-category", TagKind::Primary, label, cx)),
        )
}
