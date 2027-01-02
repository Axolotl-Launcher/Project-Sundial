// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Page, RootView};
use axlauncher_core::desktop::content_catalog::Provider;
use axlauncher_ui::{AppContext, Palette, WindowOptions, accessibility_snapshots, kit, px, size};
use gpui::{Modifiers, TestAppContext, VisualTestContext};

#[test]
fn project_header_remains_navigable_during_the_first_lookup() -> gpui::Result<()> {
    with_shell(check_project_trail)
}

fn with_shell(
    check: impl FnOnce(&mut VisualTestContext, gpui::Entity<RootView>),
) -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| RootView::new(crate::Startup::from_snapshot(snapshot), window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    app.update(|cx| axlauncher_ui::NavigationLayout::Sidebar.apply(cx));
    window.simulate_resize(size(px(720.), px(620.)));
    check(&mut window, view);
    app.quit();
    Ok(())
}

fn check_project_trail(window: &mut VisualTestContext, view: gpui::Entity<RootView>) {
    let discover = view.update(window, |root, cx| {
        root.page = Page::Discover;
        cx.notify();
        root.discover.clone()
    });
    window.update(|window, cx| {
        discover.update(cx, |discover, cx| {
            discover.open_project(Provider::Modrinth, "project".into(), None, window, cx);
        })
    });
    let back = window.update(|window, cx| {
        window.draw(cx).clear(cx);
        accessibility_snapshots(window)
            .into_iter()
            .find(|node| node.label() == Some(crate::i18n::tr(cx, "discover.back-to-results")))
            .unwrap()
            .bounds()
    });
    assert!(back.bottom() <= axlauncher_ui::TITLE_BAR_HEIGHT && back.size.width > px(0.));
    let arrow = window.debug_bounds("navigate-back").unwrap();
    let brand = window.debug_bounds("shell-title-bar-brand").unwrap();
    let divider = window.debug_bounds("title-path-divider").unwrap();
    assert!(brand.right() < divider.left() && divider.right() < arrow.left());
    assert!(arrow.right() <= back.left() && arrow.bottom() <= axlauncher_ui::TITLE_BAR_HEIGHT);
    assert_eq!(arrow.center().y, brand.center().y);
    window.simulate_click(back.center(), Modifiers::default());
    window.update(|window, cx| window.draw(cx).clear(cx));
    assert!(window.debug_bounds("current-page").is_some());
    window.update(|_, cx| assert_eq!(view.read(cx).page, Page::Discover));
    assert!(window.debug_bounds("navigate-back").is_none());
}

#[test]
fn seed_map_trail_returns_to_the_lab_picker() -> gpui::Result<()> {
    with_shell(check_lab_trail)
}

fn check_lab_trail(window: &mut VisualTestContext, view: gpui::Entity<RootView>) {
    window.simulate_resize(size(px(1340.), px(860.)));
    view.update(window, |root, cx| {
        root.page = Page::Lab;
        cx.notify();
    });
    let enter = window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let id = gpui::ElementId::from(("lab-enter", 0usize));
        accessibility_snapshots(window)
            .into_iter()
            .find(|node| node.path().last() == Some(&id))
            .unwrap()
            .bounds()
    });
    window.simulate_click(enter.center(), Modifiers::default());
    let back = window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let nodes = accessibility_snapshots(window);
        assert!(nodes.iter().any(|node| node.label()
            == Some(crate::i18n::tr(cx, "seed-map.title"))
            && node.bounds().bottom() <= axlauncher_ui::TITLE_BAR_HEIGHT));
        nodes
            .iter()
            .find(|node| node.path().last() == Some(&gpui::ElementId::from("lab-back-to-tools")))
            .unwrap()
            .bounds()
    });
    let input = window.update(|w, cx| {
        accessibility_snapshots(w)
            .into_iter()
            .find(|node| node.label() == Some(crate::i18n::tr(cx, "seed-map.seed")))
            .unwrap()
            .bounds()
    });
    window.simulate_click(input.center(), Modifiers::default());
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        assert!(w.context_stack().iter().any(|ctx| ctx.contains("Input")));
    });
    window.simulate_keystrokes("alt-left");
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        assert!(view.read(cx).lab.read(cx).tool_title(cx).is_some());
        w.blur(cx);
    });
    window.simulate_click(back.center(), Modifiers::default());
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        assert!(view.read(cx).lab.read(cx).tool_title(cx).is_none());
    });
    assert!(window.debug_bounds("current-page").is_some());
    check_back_inputs(window, enter.center());
}

fn check_back_inputs(window: &mut VisualTestContext, enter: gpui::Point<gpui::Pixels>) {
    for input in ["button", "keyboard", "mouse"] {
        window.simulate_click(enter, Modifiers::default());
        window.update(|w, cx| w.draw(cx).clear(cx));
        let arrow = window.debug_bounds("navigate-back").unwrap();
        match input {
            "button" => window.simulate_click(arrow.center(), Modifiers::default()),
            "keyboard" => window.simulate_keystrokes("alt-left"),
            _ => {
                window.simulate_event(gpui::MouseDownEvent {
                    button: gpui::MouseButton::Navigate(gpui::NavigationDirection::Back),
                    position: enter,
                    ..Default::default()
                });
            }
        }
        window.update(|w, cx| w.draw(cx).clear(cx));
        assert!(window.debug_bounds("navigate-back").is_none(), "{input}");
        assert!(window.debug_bounds("current-page").is_some());
    }
}
