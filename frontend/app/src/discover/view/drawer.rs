// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The floating preview drawer: the project's art and summary, the release
//! that matches the context, and the action for that context.

use axlauncher_core::desktop::content_catalog::{ProjectSummary, ReleaseChannel, VersionSummary};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DRAWER_INSET, DesignIcon, Disableable, ElementId,
    IconName, IntoElement, ObjectFit, Skeleton, TagKind, Window, div, drawer_body, drawer_cover,
    drawer_header, drawer_header_rule, drawer_icon, drawer_icon_button, drawer_name,
    drawer_release, drawer_rule, drawer_section, drawer_summary, h_flex, img, motion,
    preview_drawer, secondary_button, tag, v_flex,
};

use super::super::preview::{Preview, PreviewDetails};
use super::super::project_icon::icon_image;
use super::super::project_labels::{category_labels, compact_count, primary_name};
use super::super::{Discover, provider_label};
use super::modpacks::channel_label;
use super::{error_label, muted};
use crate::byte_size::byte_size;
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
        let project = preview_project(preview);
        let images = &self.images;
        let content_key = format!(
            "discover-drawer-content:{}:{}",
            provider_label(preview.origin.source),
            preview.origin.id
        );
        let body = v_flex()
            .id("discover-drawer-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(motion::fade_in(
                self.drawer_content(preview, project, images, window, cx),
                ElementId::Name(content_key.into()),
            ));
        let drawer = preview_drawer(cx)
            .id("discover-drawer")
            .occlude()
            .on_mouse_down_out(cx.listener(|_, _, window, cx| {
                // Results register their press after this capture-phase check.
                cx.defer_in(window, |view, _, cx| view.dismiss_outside(cx));
            }))
            .child(self.drawer_top(preview, cx))
            .child(body)
            .children(preview.picking.then(|| self.drawer_picker(project, cx)))
            .child(self.drawer_bottom(preview, project, cx));
        Some(if preview.closing {
            motion::slide_out_to_end(drawer, "discover-drawer-exit", DRAWER_INSET, DRAWER_TRAVEL)
                .into_any_element()
        } else {
            motion::slide_in_from_end(drawer, "discover-drawer-enter", DRAWER_INSET, DRAWER_TRAVEL)
                .into_any_element()
        })
    }

    fn drawer_top(&self, preview: &Preview, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        let total = self.result_projects().len();
        let position = self.preview_position();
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
                        &[("kind", super::super::kind_picker::kind_label(kind, cx))],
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
                .on_click(cx.listener(|view, _, window, cx| view.expand_preview(window, cx))),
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
        images: &axlauncher_content_render::ContentImages,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> axlauncher_ui::Div {
        let icon_url = project.and_then(|project| project.icon_url.as_deref());
        let cover = project
            .and_then(|project| project.cover_url.as_deref())
            .and_then(|url| images.load(url, window, cx))
            .map(|image| {
                img(image)
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .into_any_element()
            });
        let name = project.map_or_else(
            || preview.origin.name.clone(),
            |project| primary_name(project, cx).to_owned(),
        );
        drawer_body()
            .child(
                v_flex()
                    .w_full()
                    .child(drawer_cover(cx).children(cover))
                    .child(
                        h_flex()
                            .w_full()
                            .items_end()
                            .justify_between()
                            .child(drawer_icon(cx).child(icon_image(icon_url, images, window, cx)))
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
            .child(self.drawer_release_section(preview, cx))
    }

    fn drawer_release_section(&self, preview: &Preview, cx: &Context<'_, Self>) -> AnyElement {
        let target = self.search_target().map(|(_, target)| target);
        let note = target.map(|target| {
            let loaders = target
                .loaders()
                .iter()
                .map(|loader| super::super::instance::loader_label(loader))
                .collect::<Vec<_>>()
                .join(tr(cx, "discover.list-separator"));
            format!("{} · {loaders}", target.minecraft()).into()
        });
        let title = if target.is_some() {
            "discover.preview.matching-release"
        } else {
            "discover.preview.releases"
        };
        let body = match &preview.details {
            PreviewDetails::Loading => Skeleton::new()
                .h(axlauncher_ui::px(69.))
                .rounded_xl()
                .into_any_element(),
            PreviewDetails::Failed(error) => v_flex()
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
            PreviewDetails::Ready(details) => match self.preview_release(
                details
                    .versions
                    .as_ref()
                    .ok()
                    .map(|page| page.items.as_slice())
                    .unwrap_or_default(),
            ) {
                Some(version) => release_card(version, cx).into_any_element(),
                None => muted(
                    tr(
                        cx,
                        if target.is_some() {
                            "discover.preview.no-matching-release"
                        } else {
                            "discover.no-versions"
                        },
                    ),
                    cx,
                )
                .into_any_element(),
            },
        };
        v_flex()
            .gap_3()
            .child(drawer_section(tr(cx, title), note, cx))
            .child(body)
            .into_any_element()
    }

    /// The release the drawer offers: the newest one matching the instance,
    /// or the newest one when no instance is chosen.
    pub(super) fn preview_release<'a>(
        &self,
        versions: &'a [VersionSummary],
    ) -> Option<&'a VersionSummary> {
        let target = self.search_target().map(|(_, target)| target);
        let fits =
            |version: &&VersionSummary| target.is_none_or(|target| fits_target(version, target));
        // Prefer the newest stable release; a pre-release only when nothing stable fits.
        versions
            .iter()
            .filter(fits)
            .find(|version| version.channel == Some(ReleaseChannel::Release))
            .or_else(|| versions.iter().find(fits))
    }
}

/// Whether a release runs on the instance's game version with one of its loaders.
fn fits_target(
    version: &VersionSummary,
    target: &axlauncher_core::desktop::content_catalog::SearchTarget,
) -> bool {
    version
        .game_versions
        .iter()
        .any(|game| game == target.minecraft())
        && version
            .loaders
            .iter()
            .any(|loader| target.loaders().contains(loader))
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

pub(super) fn release_card(version: &VersionSummary, cx: &App) -> impl IntoElement + use<> {
    let (name, badge, facts) = release_card_parts(version, cx);
    drawer_release(name, badge, facts, cx)
}

/// A release's name, its channel tag, and its date and primary file size.
pub(in crate::discover) fn release_card_parts(
    version: &VersionSummary,
    cx: &App,
) -> (String, Option<AnyElement>, String) {
    let channel = channel_label(version.channel, cx).map(|label| {
        let kind = if version.channel == Some(ReleaseChannel::Release) {
            TagKind::Primary
        } else {
            TagKind::Snapshot
        };
        tag("discover-drawer-channel", kind, label, cx).into_any_element()
    });
    let date = version
        .date
        .as_deref()
        .map(|date| date.split_once('T').map_or(date, |(date, _)| date));
    let size = version
        .files
        .iter()
        .find(|file| file.is_primary())
        .or_else(|| version.files.first())
        .map(|file| byte_size(file.size()));
    let facts = match (date, size) {
        (Some(date), Some(size)) => format!("{date}  ·  {size}"),
        (Some(date), None) => date.to_owned(),
        (None, Some(size)) => size,
        (None, None) => String::new(),
    };
    (version.number.clone(), channel, facts)
}
