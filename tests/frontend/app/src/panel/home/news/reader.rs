// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{Entity, Palette, WindowOptions, kit, size};
use gpui::{Modifiers, TestAppContext, VisualTestContext};

type Panel = Entity<RootView>;

#[test]
fn stories_and_change_logs_open_in_place_and_return_to_the_same_offset() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (handle, view) = app.update(|cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| RootView::new(crate::Startup::from_snapshot(snapshot), window, cx))
        })
    })?;
    let mut test = VisualTestContext::from_window(handle, &app);
    test.simulate_resize(size(px(1450.), px(960.)));
    view.update(&mut test, |root, cx| {
        super::super::tests::long_feed(root);
        let feed = &mut root.home.news;
        // Keep the fixture offline by using a URL rejected before any request.
        feed.stories[0].url = "https://www.minecraft.net/en-us/article/".into();
        let mut log = feed.stories[0].clone();
        log.url.push_str("?test");
        log.title = "Version changelog".into();
        feed.releases.push(log);
        cx.notify();
    });
    draw(&mut test);
    click(&mut test, "home.section.news");
    let offset = view.read_with(&test, |root, _| root.home.scroll.offset());
    assert!(offset > px(0.));
    click(&mut test, "news-lead");
    assert!(app.opened_url().is_none());
    check_article(&mut test, &view);
    click(&mut test, "navigate-back");
    assert_eq!(
        offset,
        view.read_with(&test, |root, _| root.home.scroll.offset())
    );
    click(&mut test, "news-release");
    assert_eq!(
        view.read_with(&test, |root, cx| root.article_title(cx).unwrap().to_owned()),
        "Version changelog"
    );
    test.simulate_keystrokes("alt-left");
    draw(&mut test);
    assert!(test.debug_bounds("article-column").is_none());
    assert_eq!(
        offset,
        view.read_with(&test, |root, _| root.home.scroll.offset())
    );
    app.quit();
    Ok(())
}

fn draw(test: &mut VisualTestContext) {
    test.run_until_parked();
    test.update(|window, cx| window.draw(cx).clear(cx));
}

fn click(test: &mut VisualTestContext, selector: &'static str) {
    let bounds = test
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    test.simulate_click(bounds.center(), Modifiers::default());
    draw(test);
}

fn check_article(test: &mut VisualTestContext, view: &Panel) {
    assert!(test.debug_bounds("news-original").is_some());
    click(test, "article-retry");
    let reader = view.read_with(test, |root, _| root.home.reader.clone().unwrap());
    reader.update(test, |reader, cx| {
        assert!(matches!(
            reader.status,
            Status::Failed(NewsError::InvalidResponse)
        ));
        let body = NewsBody {
            base_url: url::Url::parse("https://www.minecraft.net/en-us/article/story").unwrap(),
            html: "<h2>Changes</h2><ul><li>Item</li></ul>".repeat(40),
        };
        reader.receive(Ok(body), cx);
    });
    draw(test);
    assert!(test.debug_bounds("article-retry").is_none());
    let column = test.debug_bounds("article-column").unwrap();
    assert!(column.size.width <= px(780.) && column.size.height > px(960.));
    test.simulate_event(gpui::ScrollEvent {
        position: gpui::point(px(700.), px(470.)),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-160.))),
        ..Default::default()
    });
    draw(test);
    assert!(test.debug_bounds("article-column").unwrap().top() < column.top());
}
