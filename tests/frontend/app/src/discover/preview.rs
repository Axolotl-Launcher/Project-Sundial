// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::events::DesktopLifecycle;
use axlauncher_ui::{
    ElementId, Palette, Pixels, WindowOptions, accessibility_snapshots, kit, motion, point, px,
};
use gpui::{TestAppContext, VisualTestContext};

fn origin(source: Provider, id: &str) -> PreviewOrigin {
    PreviewOrigin {
        scroll: ScrollHandle::new(),
        source,
        id: id.into(),
        name: id.into(),
        summary: None,
    }
}

#[test]
fn a_preview_matches_its_project_and_confirmed_equivalents_only() {
    let counterpart = (Provider::CurseForge, "394468".to_owned());
    let sodium = |origin: PreviewOrigin| {
        origin.identifies(Provider::Modrinth, "AANobbMI", Some(&counterpart))
    };
    assert!(sodium(origin(Provider::Modrinth, "AANobbMI")));
    assert!(sodium(origin(Provider::CurseForge, "394468")));
    assert!(!sodium(origin(Provider::CurseForge, "AANobbMI")));
    assert!(!sodium(origin(Provider::Modrinth, "394468")));
    assert!(!origin(Provider::CurseForge, "394468").identifies(
        Provider::Modrinth,
        "AANobbMI",
        None
    ));
}

fn with_discover(run: impl FnOnce(&mut Discover, &mut Window, &mut Context<'_, Discover>)) {
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start().unwrap();
    let __events_42 = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            super::super::tests::test_discover(__events_42, window, cx)
        })
    })
    .unwrap();
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| {
        discover.update(cx, |view, cx| run(view, window, cx));
    });
    app.quit();
}

fn show_drawer(id: &str, discover: &gpui::Entity<Discover>, window: &mut VisualTestContext) {
    window.update(|window, cx| {
        discover.update(cx, |view, cx| {
            view.show_preview(
                origin(Provider::Modrinth, id),
                PreviewDetails::Failed("Offline".into()),
                window,
                cx,
            );
        })
    });
}

#[test]
fn replacing_or_closing_a_drawer_keeps_visible_icons_until_discover_closes() -> gpui::Result<()> {
    let mut app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start()?;
    let events = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            super::super::tests::test_discover(events, window, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    let (shared, project) = discover.update(&mut window, |view, cx| {
        let renderer = axlauncher_content_render::ContentRenderer::new(|_| async {
            Ok(include_bytes!("../../../../../frontend/ui/assets/loaders/fabric.png").to_vec())
        });
        view.images = renderer.cover_images(cx);
        view.project_images = renderer.cover_images(cx);
        (view.images.clone(), view.project_images.clone())
    });
    let url = "https://example.org/icon.png";
    let cart = crate::tests::watch_image(&mut app, shared, url.into());
    show_drawer("first", &discover, &mut window);
    let first = crate::tests::watch_image(&mut app, project.clone(), url.into());
    assert!(first.upgrade().is_some());
    show_drawer("second", &discover, &mut window);
    assert!(first.upgrade().is_none());
    assert!(cart.upgrade().is_some());
    let second = crate::tests::watch_image(&mut app, project, url.into());
    assert!(second.upgrade().is_some());
    discover.update(&mut window, Discover::dismiss_preview);
    assert!(second.upgrade().is_none());
    assert!(cart.upgrade().is_some());
    discover.update(&mut window, Discover::leave_discover);
    assert!(cart.upgrade().is_none());
    app.quit();
    Ok(())
}

#[test]
fn expanding_a_loading_preview_then_returning_cancels_the_lookup() {
    with_discover(|view, window, cx| {
        view.open_preview(origin(Provider::Modrinth, "AANobbMI"), window, cx);
        assert!(view.output.is_none());
        view.expand_preview(window, cx);
        assert!(view.preview.is_none());
        assert!(view.stashed.is_some());
        assert!(view.request.is_some());
        view.leave_full_page(false, window, cx);
        assert!(view.stashed.is_none());
        assert!(view.request.is_none());
        assert!(view.output.is_none());
    });
}

#[test]
fn full_page_scrolling_preserves_the_results_position_on_both_return_paths() {
    with_discover(|view, window, cx| {
        let results = point(px(0.), px(-584.));
        view.catalog_scroll().set_offset(results);
        view.open_preview(origin(Provider::Modrinth, "AANobbMI"), window, cx);
        let drawer = point(px(0.), px(-320.));
        view.preview
            .as_ref()
            .unwrap()
            .origin
            .scroll
            .set_offset(drawer);
        for reopen in [true, false] {
            view.expand_preview(window, cx);
            assert_eq!(view.catalog_scroll().offset().y, px(0.));
            view.catalog_scroll().set_offset(point(px(0.), px(-170.)));
            view.leave_full_page(reopen, window, cx);
            assert_eq!(view.catalog_scroll().offset(), results);
            assert_eq!(
                view.preview.as_ref().map(|p| p.origin.scroll.offset()),
                reopen.then_some(drawer)
            );
        }
    });
}

#[test]
fn reversing_the_drawer_keeps_its_position_and_only_the_final_close_removes_it() -> gpui::Result<()>
{
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start().expect("start desktop services");
    let __events_104 = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(false);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            super::super::tests::test_discover(__events_104, window, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    let project = origin(Provider::Modrinth, "AANobbMI");
    window.update(|_, cx| {
        discover.update(cx, |view, cx| {
            view.preview = Some(Preview {
                origin: project.clone(),
                details: PreviewDetails::Failed("Offline".into()),
                closing: false,
                keep_open: false,
                picking: false,
                cancel: None,
            });
            cx.notify();
        });
    });
    let start = drawer_position(&mut window);
    window.deactivate_window();
    app.read(|cx| {
        assert!(
            discover
                .read(cx)
                .preview
                .as_ref()
                .is_some_and(|preview| !preview.closing)
        )
    });
    window.update(|window, _| window.activate_window());
    app.executor().advance_clock(motion::ENTER_DURATION / 3);
    let entering = drawer_position(&mut window);
    assert!(entering < start);
    window.update(|_, cx| discover.update(cx, Discover::close_preview));
    assert_eq!(drawer_position(&mut window), entering);
    app.executor().advance_clock(motion::EXIT_DURATION / 4);
    let leaving = drawer_position(&mut window);
    assert!(leaving > entering);
    window.update(|window, cx| {
        discover.update(cx, |view, cx| view.open_preview(project, window, cx));
    });
    assert_eq!(drawer_position(&mut window), leaving);
    app.executor().advance_clock(motion::ENTER_DURATION);
    assert!(drawer_position(&mut window) < entering);
    window.update(|_, cx| discover.update(cx, Discover::close_preview));
    drawer_position(&mut window);
    app.executor().advance_clock(motion::EXIT_DURATION);
    window.update(|window, cx| window.draw(cx).clear(cx));
    app.update(|cx| assert!(discover.read(cx).preview.is_none()));
    app.quit();
    Ok(())
}

fn drawer_position(window: &mut VisualTestContext) -> Pixels {
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let close = ElementId::from("discover-drawer-close");
        accessibility_snapshots(window)
            .into_iter()
            .find(|node| node.path().contains(&close))
            .expect("drawer close button")
            .bounds()
            .left()
    })
}
