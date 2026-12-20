// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn only_known_change_logs_leave_the_news_grid() {
    let mut article = Article {
        title: "Java Edition Release Candidate".into(),
        author: String::new(),
        image: None,
        url: String::new(),
        time: None,
        description: String::new(),
    };
    assert_eq!(release(&article), None);
    article.author = "Java Team".into();
    assert_eq!(release(&article), Some("news.rc"));
    article.title = "Java Edition Pre-Release 1".into();
    assert_eq!(release(&article), Some("news.pre"));
    article.author.clear();
    article.title = "Bedrock Changelog".into();
    assert_eq!(release(&article), Some("news.bedrock"));
}

#[test]
fn retry_keeps_earlier_stories_and_the_same_page_number() {
    let app = gpui::TestAppContext::single();
    app.update(|cx| {
        axlauncher_ui::kit::init(cx);
        let mut feed = Feed::new(cx);
        let story = Article {
            title: "Story".into(),
            url: "https://www.minecraft.net/en-us/article/story".into(),
            image: None,
            description: String::new(),
            author: String::new(),
            time: None,
        };
        feed.accept(
            1,
            Ok(NewsPage {
                articles: vec![story],
                more: true,
            }),
        );
        assert_eq!(feed.begin_load(), Some(2));
        assert_eq!(feed.begin_load(), None);
        feed.accept(2, Err(NewsError::Unavailable));
        assert_eq!(feed.next, Some(2));
        assert_eq!(feed.stories.len(), 1);
        assert!(!feed.loading);
        assert_eq!(feed.begin_load(), None);
        feed.retry();
        assert_eq!(feed.begin_load(), Some(2));
    });
    app.quit();
}

#[cfg(debug_assertions)]
pub(in crate::panel::home) fn long_feed(view: &mut RootView) {
    let articles = (0..18)
        .map(|i| Article {
            title: format!("Story {i}"),
            url: format!("https://www.minecraft.net/en-us/article/story-{i}"),
            image: None,
            description: String::new(),
            author: String::new(),
            time: None,
        })
        .collect();
    view.home.news.accept(
        1,
        Ok(NewsPage {
            articles,
            more: false,
        }),
    );
}
