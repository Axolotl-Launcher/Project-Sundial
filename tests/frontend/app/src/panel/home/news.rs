// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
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
            .child(Grid::new(width).placeholders(true, true, cx))
    }
}

#[cfg(debug_assertions)]
#[test]
fn loading_news_ends_at_the_last_card_below_the_quick_rows() -> gpui::Result<()> {
    use axlauncher_ui::{Palette, WindowOptions, kit, size};
    use gpui::{TestAppContext, VisualTestContext};

    let app = TestAppContext::single();
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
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
        let items = window.debug_bounds("home-quick-loading").unwrap();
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

#[cfg(debug_assertions)]
#[test]
fn leaving_home_releases_news_pixels_and_preserves_the_feed() -> gpui::Result<()> {
    use crate::panel::shell::Page;
    use axlauncher_storage::DataDir;

    let temp = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(temp.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let mut app = gpui::TestAppContext::single();
    let (mut window, view) =
        super::super::home_window(&app, crate::Startup::from_snapshot(snapshot))?;
    let images = view.update(&mut window, |root, cx| {
        long_feed(root);
        let renderer = axlauncher_content_render::ContentRenderer::new(|_| async {
            Ok(include_bytes!("../../../../../../frontend/ui/assets/loaders/fabric.png").to_vec())
        });
        root.home.news.images = renderer.images(cx);
        root.home.news.images.clone()
    });
    let banner =
        crate::tests::watch_image(&mut app, images, "https://example.org/banner.png".into());
    assert!(banner.upgrade().is_some());
    window.update(|window, cx| {
        view.update(cx, |root, cx| root.navigate(Page::Instances, window, cx));
    });
    app.run_until_parked();
    assert!(banner.upgrade().is_none());
    app.read(|cx| assert_eq!(view.read(cx).home.news.stories.len(), 18));
    app.quit();
    Ok(())
}

#[cfg(debug_assertions)]
#[test]
fn idle_home_and_versionless_profiles_do_not_drive_the_animation_loop() -> gpui::Result<()> {
    use super::super::{Section, launch::Phase};
    use axlauncher_state::profile::{self, Profile};
    use axlauncher_storage::{DataDir, DataPath};
    use axlauncher_ui::{AppContext, Palette, WindowOptions, kit};
    use gpui::{TestAppContext, VisualTestContext};

    let temp = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(temp.path())?.with_isolated_accounts();
    let profile = Profile::new("No version", None);
    let directory = data.path(DataPath::Profiles).join(profile.id());
    std::fs::create_dir_all(&directory)?;
    profile::save(&directory, &profile)?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            let view =
                cx.new(|cx| RootView::new(crate::Startup::from_snapshot(snapshot), window, cx));
            crate::enable_standard_balanced_motion(cx);
            view
        })
    })?;
    let mut test = VisualTestContext::from_window(handle, &app);
    test.simulate_resize(axlauncher_ui::size(px(1200.), px(850.)));
    super::super::tests::wait_for_accounts(&app, &view);
    let mut idle = None;
    for _ in 0..10 {
        idle = Some(frame(&mut test, &app));
        if idle == Some(0) {
            break;
        }
    }
    assert_eq!(idle, Some(0), "idle home kept driving animation frames");
    let placeholder = test.debug_bounds("news-placeholder").unwrap();
    view.update(&mut test, |root, cx| {
        let entry = root.instances.selected().unwrap();
        assert_eq!(root.home_phase(entry, cx), Phase::MissingVersion);
        assert_eq!(root.home.news.begin_load(), Some(1));
    });
    assert_eq!(frame(&mut test, &app), 0);
    go_to(&view, &mut test, Section::News);
    for _ in 0..3 {
        frame(&mut test, &app);
    }
    assert!(frame(&mut test, &app) > 0);
    assert_eq!(
        placeholder.size,
        test.debug_bounds("news-loading").unwrap().size
    );
    check_news_loading_states(&view, &mut test, &app);
    go_to(&view, &mut test, Section::Instance);
    for _ in 0..4 {
        frame(&mut test, &app);
    }
    assert_eq!(frame(&mut test, &app), 0);
    app.quit();
    Ok(())
}

#[cfg(debug_assertions)]
fn check_news_loading_states(
    view: &axlauncher_ui::Entity<RootView>,
    test: &mut gpui::VisualTestContext,
    app: &gpui::TestAppContext,
) {
    app.update(crate::enable_reduced_motion);
    for _ in 0..3 {
        frame(test, app);
    }
    assert_eq!(frame(test, app), 0);
    app.update(crate::enable_standard_balanced_motion);
    frame(test, app);
    assert!(frame(test, app) > 0);
    view.update(&mut *test, |root, cx| {
        long_feed(root);
        root.home.news.next = Some(2);
        assert_eq!(root.home.news.begin_load(), Some(2));
        cx.notify();
    });
    for _ in 0..3 {
        frame(test, app);
    }
    assert_eq!(frame(test, app), 0, "page two is below the viewport");
    view.update(&mut *test, |root, cx| {
        root.home.news.accept(2, Err(NewsError::Unavailable));
        cx.notify();
    });
    frame(test, app);
    assert_eq!(frame(test, app), 0);
    view.update(&mut *test, |root, cx| {
        root.home.news.retry();
        root.home.news.stories.clear();
        assert_eq!(root.home.news.begin_load(), Some(2));
        cx.notify();
    });
    for _ in 0..3 {
        frame(test, app);
    }
    assert!(frame(test, app) > 0);
}

#[cfg(debug_assertions)]
fn frame(test: &mut gpui::VisualTestContext, app: &gpui::TestAppContext) -> usize {
    app.executor()
        .advance_clock(std::time::Duration::from_millis(250));
    test.run_until_parked();
    test.update(|w, cx| {
        w.simulate_next_frame(cx);
        w.draw(cx).clear(cx);
        w.simulate_next_frame(cx)
    })
}

#[cfg(debug_assertions)]
fn go_to(
    view: &axlauncher_ui::Entity<RootView>,
    test: &mut gpui::VisualTestContext,
    section: super::super::Section,
) {
    test.update(|window, cx| {
        view.update(cx, |root, cx| {
            root.home_scroll(
                super::super::scroll::Input::Section(section),
                Geometry::new(window),
                cx,
            )
        });
    });
}
