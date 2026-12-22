// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Minecraft articles and release notes share one feed and a dedicated reader.

mod reader;
use super::{Geometry, RootView, recent};
use crate::i18n::tr;
use axlauncher_content_render::ContentImages;
use axlauncher_core::desktop::content_catalog::{
    NewsArticle as Article, NewsError, NewsPage, minecraft_news,
};
use axlauncher_ui::{
    ActiveTheme, App, Context, DesignIcon, Div, FontWeight, Icon, ObjectFit, Pixels, Skeleton,
    StyledImage, SurfaceLevels, Window, div, h_flex, img, library, prelude::*, px, v_flex,
};
pub(super) use reader::Reader;
use std::collections::HashSet;

const SITE: &str = "https://www.minecraft.net/en-us/articles";
const GAP: Pixels = px(22.);

type OpenArticle = std::rc::Rc<dyn Fn(&str, &mut App)>;

fn formatted_date(time: u64, format: &str) -> Option<String> {
    let stamp = jiff::Timestamp::from_second(i64::try_from(time).ok()?).ok()?;
    Some(
        stamp
            .to_zoned_datetime(jiff::tz::TimeZone::system())
            .strftime(format)
            .to_string(),
    )
}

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

    fn article(&self, url: &str) -> Option<(Article, ContentImages)> {
        let article = self
            .stories
            .iter()
            .chain(&self.releases)
            .find(|a| a.url == url)?;
        Some((article.clone(), self.images.clone()))
    }

    fn begin_load(&mut self) -> Option<u32> {
        let page = self.next?;
        if self.loading || self.error.is_some() {
            return None;
        }
        self.loading = true;
        Some(page)
    }

    fn retry(&mut self) {
        self.error = None;
    }

    fn toggle_releases(&mut self) {
        self.expanded = !self.expanded;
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
        let Some(number) = self.home.news.begin_load() else {
            return;
        };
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
        let load = cx.listener(|view, _, _, cx| {
            view.home.news.retry();
            view.load_news(cx);
        });
        let toggle = cx.listener(|view, _, _, cx| {
            view.home.news.toggle_releases();
            cx.notify();
        });
        let owner = cx.weak_entity();
        let open: OpenArticle = std::rc::Rc::new(move |url, cx| {
            owner
                .update(cx, |root, cx| root.open_article(url, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Home closed"));
        });
        self.home.news.section(g, window, cx, load, toggle, open)
    }
}

impl Feed {
    fn section(
        &self,
        g: Geometry,
        window: &mut Window,
        cx: &mut App,
        load: impl Fn(&axlauncher_ui::ClickEvent, &mut Window, &mut App) + 'static,
        toggle: impl Fn(&axlauncher_ui::ClickEvent, &mut Window, &mut App) + 'static,
        open: OpenArticle,
    ) -> Div {
        let (section, width) = g.section(window);
        let cols = if width >= px(900.) {
            3
        } else if width >= px(560.) {
            2
        } else {
            1
        };
        let tile = ((width + GAP) / cols as f32 - GAP).floor();
        let mut section = section.gap(GAP).child(news_heading(cx));
        let size = Grid { width, cols, tile };
        if !self.seen.is_empty() {
            section = self.grid(section, size, window, cx, toggle, open);
        }
        if let Some(error) = &self.error {
            return Self::failure(section, error, cx, load);
        }
        if self.loading || self.seen.is_empty() && self.next.is_some() {
            return section.child(skeleton(tile, cols, self.seen.is_empty(), cx));
        }
        if self.next.is_none() {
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
                .on_click(load),
        )
    }
}

struct Grid {
    width: Pixels,
    tile: Pixels,
    cols: usize,
}
impl Feed {
    fn grid(
        &self,
        mut section: Div,
        size: Grid,
        window: &mut Window,
        cx: &mut App,
        toggle: impl Fn(&axlauncher_ui::ClickEvent, &mut Window, &mut App) + 'static,
        open: OpenArticle,
    ) -> Div {
        let Grid { width, tile, cols } = size;
        let hero = if cols == 3 { tile * 2. + GAP } else { width };
        let mut first = h_flex().items_start().gap(GAP).flex_wrap();
        if let Some(article) = self.stories.first() {
            first = first.child(self.card(article, hero, true, window, cx, open.clone()));
        }
        let side = if cols == 3 && !self.stories.is_empty() {
            tile
        } else {
            width
        };
        section = section.child(first.child(self.logs(side, cx, toggle, open.clone())));
        let cards = self
            .stories
            .iter()
            .skip(1)
            .map(|a| self.card(a, tile, false, window, cx, open.clone()));
        section = section.child(h_flex().gap(GAP).flex_wrap().items_start().children(cards));
        section
    }
    fn failure(
        section: Div,
        error: &NewsError,
        cx: &App,
        retry: impl Fn(&axlauncher_ui::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Div {
        let key = if *error == NewsError::Offline {
            "news.offline"
        } else {
            "news.failed"
        };
        let retry = library::button("news-retry", library::Tone::Normal, cx)
            .label(tr(cx, "home.launch.retry"))
            .on_click(retry);
        section.child(
            h_flex()
                .gap_3()
                .justify_center()
                .py_8()
                .child(tr(cx, key))
                .child(retry),
        )
    }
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
