// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Minecraft articles and release notes share a cursor, not a grid.
use super::{Geometry, RootView, recent, sticky};
use crate::i18n::tr;
use axlauncher_content_render::ContentImages;
use axlauncher_core::desktop::content_catalog::{
    NewsArticle as Article, NewsError, NewsPage, minecraft_news,
};
use axlauncher_ui::{
    ActiveTheme, App, Context, DesignIcon, Div, FontWeight, Icon, ObjectFit, PageLayout, Pixels,
    Skeleton, StyledImage, SurfaceLevels, Window, div, h_flex, img, library, prelude::*, px,
    v_flex,
};
use std::collections::HashSet;

const SITE: &str = "https://www.minecraft.net/en-us/articles";
const GAP: Pixels = px(22.);

pub(super) struct Feed {
    images: ContentImages,
    stories: Vec<Article>,
    releases: Vec<Article>,
    seen: HashSet<String>,
    next: Option<u32>,
    loading: bool,
    error: Option<NewsError>,
    expanded: bool,
}

impl Feed {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            images: crate::project_content::renderer().images(cx),
            stories: Vec::new(),
            releases: Vec::new(),
            seen: HashSet::new(),
            next: Some(1),
            loading: false,
            error: None,
            expanded: false,
        }
    }

    pub(super) fn initial(&self) -> bool {
        self.next == Some(1)
    }
    fn accept(&mut self, number: u32, result: Result<NewsPage, NewsError>) {
        self.loading = false;
        let page = match result {
            Ok(p) => p,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        let before = self.seen.len();
        let (logs, stories): (Vec<_>, Vec<_>) = page
            .articles
            .into_iter()
            .filter(|a| self.seen.insert(a.url.clone()))
            .partition(|a| release(a).is_some());
        self.releases.extend(logs);
        self.stories.extend(stories);
        self.next = (page.more && self.seen.len() > before).then_some(number + 1);
    }
}

impl RootView {
    fn receive_news(
        &mut self,
        number: u32,
        result: Result<NewsPage, NewsError>,
        cx: &mut Context<'_, Self>,
    ) {
        self.home.news.accept(number, result);
        cx.notify();
    }
    pub(super) fn load_news(&mut self, cx: &mut Context<'_, Self>) {
        let feed = &mut self.home.news;
        let Some(number) = feed.next else {
            return;
        };
        if feed.loading || feed.error.is_some() {
            return;
        }
        feed.loading = true;
        let runtime = self.events.runtime();
        let job = cx.background_spawn(async move { minecraft_news(&runtime, number) });
        cx.spawn(async move |view, cx| {
            let result = job.await;
            view.update(cx, |view, cx| view.receive_news(number, result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error,"Home closed"));
        })
        .detach();
        cx.notify();
    }

    pub(super) fn home_news(
        &self,
        g: Geometry,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let feed = &self.home.news;
        let layout = PageLayout::new(window);
        let width = layout.content_width() + layout.inset() * 2. - g.inset * 2. - px(68.);
        let cols = if width >= px(900.) {
            3
        } else if width >= px(560.) {
            2
        } else {
            1
        };
        let tile = ((width + GAP) / cols as f32 - GAP).floor();
        let mut section = v_flex()
            .w_full()
            .min_h(g.page)
            .flex_shrink_0()
            .pt(sticky::HEIGHT + px(36.))
            .pl(g.inset)
            .pr(g.inset + px(68.))
            .pb_8()
            .gap(GAP)
            .child(news_heading(cx));
        let size = Grid { width, cols, tile };
        if !feed.seen.is_empty() {
            section = grid(section, feed, size, window, cx);
        }
        if let Some(error) = &feed.error {
            return failure(section, error, cx);
        }
        if feed.loading || feed.seen.is_empty() && feed.next.is_some() {
            return section.child(skeleton(tile, cols, feed.seen.is_empty(), cx));
        }
        if feed.next.is_none() {
            return section.child(
                div()
                    .text_center()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(cx, "news.end")),
            );
        }
        section.child(
            library::button("news-more", library::Tone::Plain, cx)
                .label(tr(cx, "news.more"))
                .on_click(cx.listener(|view, _, _, cx| view.load_news(cx))),
        )
    }
}

struct Grid {
    width: Pixels,
    tile: Pixels,
    cols: usize,
}
fn grid(
    mut section: Div,
    feed: &Feed,
    size: Grid,
    window: &mut Window,
    cx: &mut Context<'_, RootView>,
) -> Div {
    let Grid { width, tile, cols } = size;
    let hero = if cols == 3 { tile * 2. + GAP } else { width };
    let mut first = h_flex().items_start().gap(GAP).flex_wrap();
    if let Some(article) = feed.stories.first() {
        first = first.child(feed.card(article, hero, true, window, cx));
    }
    let side = if cols == 3 && !feed.stories.is_empty() {
        tile
    } else {
        width
    };
    section = section.child(first.child(feed.logs(side, cx)));
    let cards = feed
        .stories
        .iter()
        .skip(1)
        .map(|a| feed.card(a, tile, false, window, cx));
    section = section.child(h_flex().gap(GAP).flex_wrap().items_start().children(cards));
    section
}
fn failure(section: Div, error: &NewsError, cx: &Context<'_, RootView>) -> Div {
    let key = if *error == NewsError::Offline {
        "news.offline"
    } else {
        "news.failed"
    };
    let retry = library::button("news-retry", library::Tone::Normal, cx)
        .label(tr(cx, "home.launch.retry"))
        .on_click(cx.listener(|view, _, _, cx| {
            view.home.news.error = None;
            view.load_news(cx);
        }));
    section.child(
        h_flex()
            .gap_3()
            .justify_center()
            .py_8()
            .child(tr(cx, key))
            .child(retry),
    )
}
mod cards;
use cards::{news_heading, skeleton};
fn release(article: &Article) -> Option<&'static str> {
    let title = article.title.to_ascii_lowercase();
    if article.author.trim() != "Java Team" && !title.contains("changelog") {
        return None;
    }
    Some(if title.contains("bedrock") {
        "news.bedrock"
    } else if title.contains("release candidate") {
        "news.rc"
    } else if title.contains("pre-release") {
        "news.pre"
    } else {
        "news.stable"
    })
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/home/news.rs"]
pub(super) mod tests;
