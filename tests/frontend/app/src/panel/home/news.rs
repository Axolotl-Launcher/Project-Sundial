// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[cfg(debug_assertions)]
struct PendingHome;

#[cfg(debug_assertions)]
impl axlauncher_ui::Render for PendingHome {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let width = window.viewport_size().width;
        v_flex()
            .w_full()
            .child(recent::placeholder(cx))
            .child(Grid::new(width).skeleton(true, cx))
    }
}

#[cfg(debug_assertions)]
#[test]
fn loading_news_ends_at_the_last_card_below_the_recent_rows() -> gpui::Result<()> {
    use axlauncher_ui::{Palette, WindowOptions, kit, size};
    use gpui::{TestAppContext, VisualTestContext};

    let app = TestAppContext::single();
    let (handle, _) = app.update(|cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| PendingHome)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    for width in [340., 1100.] {
        window.simulate_resize(size(px(width), px(1200.)));
        let last_card = window.update(|w, cx| {
            w.draw(cx).clear(cx);
            w.painted_quads()
                .into_iter()
                .map(|quad| quad.bounds.map(|v| px(v.as_f32() / w.scale_factor())))
                .filter(|rect| (px(250.)..px(350.)).contains(&rect.size.height))
                .map(|rect| rect.bottom())
                .max_by(|a, b| a.partial_cmp(b).unwrap())
                .unwrap()
        });
        let items = window.debug_bounds("home-recent-loading").unwrap();
        let news = window.debug_bounds("news-loading").unwrap();
        assert!(items.bottom() <= news.top() && items.size.height >= px(210.));
        assert_eq!(news.size.width, px(width));
        assert!(
            (news.bottom() - last_card).abs() <= px(1.),
            "{news:?} versus {last_card:?}"
        );
    }
    app.quit();
    Ok(())
}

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
