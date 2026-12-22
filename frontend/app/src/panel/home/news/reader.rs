// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The article owns its request and scroll area. The feed keeps its place underneath.

use axlauncher_content_render::{ContentDocument, ContentImages, ContentType, ImageState};
use axlauncher_core::desktop::{
    DesktopRuntime,
    content_catalog::{NewsArticle, NewsBody, NewsError, minecraft_article},
};
use axlauncher_ui::{
    ActiveTheme, App, AppContext, Context, DesignIcon, Div, FontWeight, IntoElement, ObjectFit,
    PageLayout, Render, Skeleton, StyledImage, Task, Window, div, h_flex, img, library,
    page_scroll, prelude::*, px, v_flex,
};

use super::{RootView, formatted_date};
use crate::i18n::tr;

pub(in crate::panel::home) struct Reader {
    story: NewsArticle,
    images: ContentImages,
    runtime: DesktopRuntime,
    status: Status,
}

enum Status {
    Loading { _request: Task<()> },
    Ready(Box<ContentDocument>),
    Failed(NewsError),
}

impl RootView {
    pub(in crate::panel) fn prepare_article(
        &mut self,
        url: &str,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        let Some((story, images)) = self.home.news.article(url) else {
            return false;
        };
        let runtime = self.events.runtime();
        self.home.reader = Some(cx.new(|cx| Reader::new(story, images, runtime, cx)));
        true
    }

    pub(in crate::panel) fn article_title<'a>(&'a self, cx: &'a App) -> Option<&'a str> {
        self.home
            .reader
            .as_ref()
            .map(|reader| reader.read(cx).title())
    }

    pub(in crate::panel) fn article_body(&self) -> Option<axlauncher_ui::AnyElement> {
        self.home.reader.clone().map(IntoElement::into_any_element)
    }

    pub(in crate::panel) fn close_article(&mut self) {
        self.home.reader = None;
    }
}

impl Reader {
    fn new(
        story: NewsArticle,
        images: ContentImages,
        runtime: DesktopRuntime,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let status = Self::request(&story.url, &runtime, cx);
        Self {
            story,
            images,
            runtime,
            status,
        }
    }

    fn title(&self) -> &str {
        &self.story.title
    }

    fn request(url: &str, runtime: &DesktopRuntime, cx: &mut Context<'_, Self>) -> Status {
        let url = url.to_owned();
        let runtime = runtime.clone();
        let job = cx.background_spawn(async move { minecraft_article(&runtime, &url) });
        let request = cx.spawn(async move |reader, cx| {
            let result = job.await;
            reader
                .update(cx, |view, cx| view.receive(result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Article closed"));
        });
        Status::Loading { _request: request }
    }

    fn receive(&mut self, result: Result<NewsBody, NewsError>, cx: &mut Context<'_, Self>) {
        self.status = match result {
            Ok(body) => Status::Ready(Box::new(crate::project_content::renderer().document(
                ContentType::Html,
                &body.html,
                Some(body.base_url),
                cx,
            ))),
            Err(error) => Status::Failed(error),
        };
        cx.notify();
    }

    fn header(&self, cx: &App) -> Div {
        let date = self
            .story
            .time
            .and_then(|time| formatted_date(time, tr(cx, "news.article-date")));
        let author = (!self.story.author.is_empty()).then_some(self.story.author.clone());
        let meta = author
            .into_iter()
            .chain(date)
            .collect::<Vec<_>>()
            .join(tr(cx, "modpack-install.detail-separator"));
        let url = self.story.url.clone();
        let original = library::button("news-original", library::Tone::Plain, cx)
            .debug_selector(|| "news-original".into())
            .icon(DesignIcon::ArrowUpRight)
            .label(tr(cx, "news.original"))
            .on_click(move |_, _, cx| cx.open_url(&url));
        v_flex()
            .gap_3()
            .w_full()
            .child(
                div()
                    .text_size(px(30.))
                    .line_height(px(39.))
                    .font_weight(FontWeight::BOLD)
                    .child(self.title().to_owned()),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(meta),
                    )
                    .child(original),
            )
    }

    fn content(&self, cx: &Context<'_, Self>) -> Div {
        let body = v_flex().gap_3().w_full().min_w_0().flex_none();
        match &self.status {
            Status::Ready(document) => body.child(document.view().scrollable(false)),
            Status::Loading { .. } => body
                .child(
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr(cx, "news.article-loading")),
                )
                .child(Skeleton::new().w_full().h(px(16.)))
                .child(Skeleton::new().w_2_3().h(px(16.))),
            Status::Failed(error) => body.child(self.failure(error, cx)),
        }
    }

    fn failure(&self, error: &NewsError, cx: &Context<'_, Self>) -> Div {
        let key = match error {
            NewsError::Offline => "news.offline",
            NewsError::InvalidResponse => "news.article-unsupported",
            NewsError::Unavailable => "news.article-failed",
        };
        let retry = library::button("article-retry", library::Tone::Normal, cx)
            .debug_selector(|| "article-retry".into())
            .icon(DesignIcon::RotateCcw)
            .label(tr(cx, "home.launch.retry"))
            .on_click(cx.listener(|view, _, _, cx| {
                view.status = Self::request(&view.story.url, &view.runtime, cx);
                cx.notify();
            }));
        v_flex()
            .items_start()
            .gap_3()
            .child(div().child(tr(cx, key)))
            .child(retry)
    }
}

impl Render for Reader {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let width = (PageLayout::new(window).content_width() - px(48.)).clamp(px(1.), px(780.));
        let cover = match self
            .images
            .load_state(self.story.image.as_deref(), window, cx)
        {
            ImageState::Ready(asset) => Some(
                img(asset)
                    .w_full()
                    .h(width / 2.34)
                    .rounded(px(14.))
                    .object_fit(ObjectFit::Cover)
                    .into_any_element(),
            ),
            ImageState::Loading => {
                Some(Skeleton::new().w_full().h(width / 2.34).into_any_element())
            }
            ImageState::Unavailable => None,
        };
        let column = v_flex()
            .debug_selector(|| "article-column".into())
            .w_full()
            .max_w(px(780.))
            .min_w_0()
            .flex_none()
            .gap_5()
            .child(self.header(cx))
            .children(cover)
            .child(self.content(cx));
        page_scroll(
            "news-reader",
            v_flex().items_center().px_6().py_8().child(column),
        )
    }
}

#[cfg(all(test, debug_assertions))]
#[path = "../../../../../../tests/frontend/app/src/panel/home/news/reader.rs"]
mod tests;
