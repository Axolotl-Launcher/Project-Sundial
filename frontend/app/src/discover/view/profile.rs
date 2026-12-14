// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The project facts shared by the preview drawer and detail page.

use axlauncher_core::desktop::content_catalog::{Contributor, ProjectLink, ProjectProfile};
use axlauncher_ui::kit::base::Link;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, DesignIcon, Div, ElementId, FontWeight, Icon, IntoElement,
    LoaderMark, ObjectFit, Skeleton, StyledImage, Window, div, drawer_section, h_flex, img,
    loader_mark, px, v_flex,
};

use super::super::{
    Discover, ProjectOutput, instance::loader_label, project_labels::all_category_labels,
};
use super::skeleton_line;
use crate::i18n::{interpolate, tr};

impl Discover {
    pub(super) fn project_profile(
        &self,
        output: &ProjectOutput,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let profile = &output.profile;
        let authors = profile
            .contributors
            .iter()
            .map(|author| self.contributor(author, window, cx))
            .collect::<Vec<_>>();
        let tags = all_category_labels(&output.project.categories, cx)
            .map(|name| chip(name, None, cx))
            .collect::<Vec<_>>();
        v_flex()
            .w_full()
            .min_w_0()
            .gap_3()
            .children(compatibility(profile, cx))
            .when(!profile.links.is_empty(), |column| {
                let links = profile
                    .links
                    .iter()
                    .enumerate()
                    .map(|(index, (kind, url))| project_link(index, kind, url.as_str(), cx));
                column.child(
                    section("discover.profile.links", cx).child(v_flex().gap_1().children(links)),
                )
            })
            .when(!tags.is_empty(), |column| {
                column.child(section("discover.profile.tags", cx).child(wrap().children(tags)))
            })
            .when(
                !authors.is_empty() || output.project.author.is_some(),
                |column| {
                    let block = section("discover.profile.authors", cx);
                    let owner = output
                        .project
                        .author
                        .as_ref()
                        .filter(|_| authors.is_empty());
                    column.child(block.children(authors).children(owner.cloned()))
                },
            )
            .children(information(output, cx))
    }

    fn contributor(&self, author: &Contributor, window: &mut Window, cx: &mut App) -> Div {
        let image = author
            .avatar
            .as_deref()
            .and_then(|url| self.images.load(url, window, cx));
        let icon = if author.organization {
            DesignIcon::Building2
        } else {
            DesignIcon::UserRound
        };
        let role = if author.organization {
            Some(tr(cx, "discover.profile.organization").to_owned())
        } else {
            author.role.clone()
        };
        let avatar = h_flex()
            .size_9()
            .justify_center()
            .rounded_lg()
            .overflow_hidden()
            .bg(cx.theme().secondary)
            .flex_shrink_0();
        let avatar = match image {
            Some(image) => avatar.child(
                img(image)
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .rounded_lg(),
            ),
            None => avatar.child(
                Icon::new(icon)
                    .size_4()
                    .text_color(cx.theme().muted_foreground),
            ),
        };
        h_flex().w_full().gap_2p5().child(avatar).child(
            v_flex()
                .min_w_0()
                .flex_1()
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(author.name.clone()),
                )
                .children(role.map(|role| {
                    div()
                        .truncate()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(role)
                })),
        )
    }
}

fn section(title: &'static str, cx: &App) -> Div {
    section_surface(cx).child(drawer_section(tr(cx, title), None, cx))
}

fn section_surface(cx: &App) -> Div {
    v_flex()
        .w_full()
        .min_w_0()
        .gap_3()
        .p_4()
        .rounded_xl()
        .bg(cx.theme().group_box)
        .border_1()
        .border_color(cx.theme().border)
        .text_sm()
        .text_color(cx.theme().foreground)
}

pub(super) fn profile_placeholder(cx: &App) -> Div {
    let fill = cx.theme().secondary_hover;
    let block = |id: &'static str| {
        let title = Skeleton::new().w_24().h_5().rounded_md().bg(fill);
        section_surface(cx).id(id).child(title)
    };
    let versions = (0..4usize).map(|slot| {
        let chip = Skeleton::new().h_6().rounded_full().bg(fill);
        div().id(("version", slot)).flex_1().child(chip)
    });
    let compatibility = block("project-loading-compatibility")
        .child(skeleton_line("game", 0.47, cx))
        .child(h_flex().gap_2().children(versions))
        .child(skeleton_line("platform", 0.36, cx))
        .child(skeleton_line("loaders", 0.72, cx));
    let links = block("project-loading-links")
        .child(skeleton_line("issues", 0.52, cx))
        .child(skeleton_line("source", 0.67, cx))
        .child(skeleton_line("wiki", 0.44, cx));
    v_flex().w_full().gap_3().child(compatibility).child(links)
}

fn wrap() -> Div {
    h_flex().w_full().flex_wrap().gap_1p5()
}

fn chip(label: String, mark: Option<AnyElement>, cx: &App) -> Div {
    h_flex()
        .gap_1p5()
        .px_2()
        .h_6()
        .rounded_full()
        .max_w_full()
        .border_1()
        .border_color(cx.theme().input)
        .bg(cx.theme().background)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .children(mark)
        .child(div().min_w_0().truncate().child(label))
}

fn compatibility(profile: &ProjectProfile, cx: &App) -> Option<Div> {
    if profile.games.is_empty() && profile.loaders.is_empty() && !profile.client && !profile.server
    {
        return None;
    }
    let mut block = section("discover.profile.compatibility", cx);
    if !profile.games.is_empty() {
        let games = game_ranges(&profile.games)
            .into_iter()
            .map(|name| chip(name, None, cx));
        block = block.child(group("discover.profile.java", wrap().children(games), cx));
    }
    if !profile.loaders.is_empty() {
        let loaders = profile.loaders.iter().map(|loader| {
            let mark = LoaderMark::for_kind(loader)
                .map(|mark| loader_mark(mark, px(14.), cx).into_any_element());
            chip(loader_label(loader).to_owned(), mark, cx)
        });
        block = block.child(group(
            "discover.profile.platform",
            wrap().children(loaders),
            cx,
        ));
    }
    if profile.client || profile.server {
        let sides = [
            (
                profile.client,
                "discover.profile.client",
                DesignIcon::Monitor,
            ),
            (
                profile.server,
                "discover.profile.server",
                DesignIcon::Server,
            ),
        ];
        let chips = sides
            .into_iter()
            .filter(|(supported, _, _)| *supported)
            .map(|(_, key, icon)| {
                chip(
                    tr(cx, key).into(),
                    Some(Icon::new(icon).size_3p5().into_any_element()),
                    cx,
                )
            });
        block = block.child(group(
            "discover.profile.environment",
            wrap().children(chips),
            cx,
        ));
    }
    Some(block)
}

fn group(key: &'static str, items: Div, cx: &App) -> Div {
    v_flex()
        .gap_1p5()
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(tr(cx, key)),
        )
        .child(items)
}

/// Collapse consecutive patch releases only. A gap always starts another chip.
fn game_ranges(games: &[String]) -> Vec<String> {
    let mut result = Vec::new();
    let stable = games.iter().map(String::as_str).filter(|version| {
        version.contains('.') && version.split('.').all(|part| part.parse::<u32>().is_ok())
    });
    let mut stable = stable.peekable();
    if stable.peek().is_none() {
        return games.to_vec();
    }
    while let Some(newest) = stable.next() {
        let mut oldest = newest;
        while let Some(previous) = stable.next_if(|candidate| adjacent(oldest, candidate)) {
            oldest = previous;
        }
        result.push(if oldest == newest {
            newest.into()
        } else {
            format!("{oldest}–{newest}")
        });
    }
    result
}

fn adjacent(newer: &str, older: &str) -> bool {
    let Some((series, patch)) = newer.rsplit_once('.') else {
        return false;
    };
    if !series.contains('.') {
        return false;
    }
    let previous = older
        .strip_prefix(series)
        .and_then(|s| s.strip_prefix('.'))
        .unwrap_or("");
    let previous = if older == series {
        Some(0)
    } else {
        previous.parse::<u32>().ok()
    };
    matches!((patch.parse::<u32>(), previous), (Ok(a), Some(b)) if b.checked_add(1) == Some(a))
}

fn project_link(index: usize, kind: &ProjectLink, url: &str, cx: &App) -> Link {
    let (icon, label) = match kind {
        ProjectLink::Issues => (
            DesignIcon::Bug,
            tr(cx, "discover.profile.issues").to_owned(),
        ),
        ProjectLink::Source => (
            DesignIcon::CodeXml,
            tr(cx, "discover.profile.source").into(),
        ),
        ProjectLink::Wiki => (DesignIcon::BookOpen, tr(cx, "discover.profile.wiki").into()),
        ProjectLink::Discord => (
            DesignIcon::MessageCircle,
            tr(cx, "discover.profile.discord").into(),
        ),
        ProjectLink::Website => (DesignIcon::Link, tr(cx, "discover.profile.website").into()),
        ProjectLink::Donate(platform) => (
            DesignIcon::Coffee,
            interpolate(tr(cx, "discover.profile.donate"), &[("platform", platform)]),
        ),
    };
    let ring = cx.theme().ring;
    let accent = cx.theme().link;
    Link::new(ElementId::named_usize("project-link", index))
        .href(url.to_owned())
        .accessibility_label(label.clone())
        .open_with(|url, _, _, cx| cx.open_url(url))
        .flex()
        .items_center()
        .gap_2()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .font_weight(FontWeight::MEDIUM)
        .text_color(cx.theme().foreground)
        .hover(move |style| style.text_color(accent))
        .focus_visible(move |style| style.border_1().border_color(ring))
        .child(Icon::new(icon).size_4())
        .child(div().min_w_0().truncate().child(label))
        .child(
            Icon::new(DesignIcon::ExternalLink)
                .size_3()
                .text_color(cx.theme().muted_foreground),
        )
}

fn information(output: &ProjectOutput, cx: &App) -> Option<Div> {
    let fields = [
        (
            DesignIcon::Scale,
            "discover.profile.license",
            output.profile.license.as_deref(),
        ),
        (
            DesignIcon::CalendarDays,
            "discover.profile.published",
            date(output.profile.published.as_deref()),
        ),
        (
            DesignIcon::Clock,
            "discover.profile.updated",
            date(output.project.updated.as_deref()),
        ),
    ];
    let items = fields
        .into_iter()
        .filter_map(|(icon, key, value)| {
            let value = value?.to_owned();
            Some(
                h_flex()
                    .gap_2()
                    .items_start()
                    .child(
                        Icon::new(icon)
                            .size_4()
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_color(cx.theme().muted_foreground)
                            .child(tr(cx, key)),
                    )
                    .child(div().min_w_0().flex_1().whitespace_normal().child(value)),
            )
        })
        .collect::<Vec<_>>();
    (!items.is_empty()).then(|| section("discover.profile.information", cx).children(items))
}

fn date(value: Option<&str>) -> Option<&str> {
    value?.split('T').next()
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/discover/view/profile.rs"]
mod tests;
