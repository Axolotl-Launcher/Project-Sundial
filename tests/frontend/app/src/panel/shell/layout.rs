// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Page, click_point, element_bounds, find_element_bounds};
use crate::panel::RootView;
use axlauncher_ui::{AppContext, Entity, Palette, WindowOptions, kit, px, size};
use gpui::{TestAppContext, VisualTestContext};

#[path = "layout/frame.rs"]
mod frame;

#[test]
fn account_sections_clip_returning_content_at_the_model_column() -> gpui::Result<()> {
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
    window.simulate_resize(size(px(1200.), px(800.)));
    view.update_in(&mut window, |root, window, cx| {
        root.select_page(Page::Accounts, window, cx)
    });
    window.update(|w, cx| w.draw(cx).clear(cx));
    let stage = window.debug_bounds("model-stage").unwrap();
    let armor = window.debug_bounds("studio.trims").unwrap();
    click_point(&mut window, armor.center());
    window.update(|w, cx| w.draw(cx).clear(cx));
    app.update(crate::enable_standard_balanced_motion);
    let library = window.debug_bounds("studio.library").unwrap();
    click_point(&mut window, library.center());
    window.update(|w, cx| w.draw(cx).clear(cx));
    let moving = window.debug_bounds("skin-Alex").unwrap();
    assert!(moving.left() < stage.right());
    window.update(|w, _| {
        let scale = w.scale_factor();
        let card = w
            .painted_quads()
            .into_iter()
            .find(|q| q.bounds == moving.scale(scale))
            .unwrap();
        assert!(card.content_mask.bounds.left() >= stage.scale(scale).right());
    });
    assert_eq!(window.debug_bounds("model-stage").unwrap(), stage);
    app.quit();
    Ok(())
}

#[test]
fn primary_pages_share_title_and_catalog_geometry() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        let options = crate::main_window_options(cx);
        let titlebar = options.titlebar.as_ref().unwrap();
        assert_eq!(titlebar.title.as_deref(), Some("Axolotl"));
        kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| RootView::new(crate::Startup::from_snapshot(snapshot), window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    app.update(|cx| axlauncher_ui::NavigationLayout::Sidebar.apply(cx));
    for width in [720., 899., 900., 1440.] {
        assert_page_layout(&mut window, &view, width);
    }
    window.run_until_parked();
    drop(view);
    app.quit();
    Ok(())
}

fn assert_page_layout(window: &mut VisualTestContext, view: &Entity<RootView>, width: f32) {
    window.simulate_resize(size(px(width), px(800.)));
    let sidebar = element_bounds(window, "main-sidebar");
    let mut title = None;
    for page in [
        Page::Home,
        Page::Discover,
        Page::Instances,
        Page::Downloads,
        Page::Lab,
        Page::Accounts,
        Page::Settings,
    ] {
        view.update(window, |root, cx| {
            root.page = page;
            cx.notify();
        });
        window.update(|w, cx| w.draw(cx).clear(cx));
        frame::assert_page_corner(window, sidebar, page);
        frame::assert_root_trail(window, page);
        assert!(find_element_bounds(window, "reload-all").is_none());
        if page == Page::Settings {
            assert_settings_layout(window, sidebar.right(), px(width));
            continue;
        }
        if page == Page::Home {
            assert!(window.debug_bounds("home.section.instance").is_some());
            continue;
        }
        if page == Page::Accounts {
            let stage = window.debug_bounds("model-stage").unwrap();
            let first = window.debug_bounds("skin-Alex").unwrap();
            assert!(stage.size.width > px(200.) && stage.size.height > px(350.));
            assert!(stage.right() < first.left());
            assert!(window.debug_bounds("skin-Zuri").unwrap().right() < px(width));
            continue;
        }
        let label = window.debug_bounds("page-title").unwrap();
        let row = window.debug_bounds("page-heading").unwrap();
        let geometry = (label.origin, label.size.height, row.right());
        assert_eq!(
            geometry,
            *title.get_or_insert(geometry),
            "{page:?} at {width}"
        );
        assert_eq!(label.left(), row.left());
        assert_eq!(row.left() - sidebar.right(), px(width) - row.right());
        if width == 1440. && matches!(page, Page::Discover | Page::Instances) {
            frame::assert_catalog_layout(window, page, sidebar.right(), px(width), row.bottom());
        }
    }
}

fn assert_settings_layout(window: &mut VisualTestContext, left: gpui::Pixels, right: gpui::Pixels) {
    assert_settings_platform(window);
    let nav = window.debug_bounds("settings-sidebar").unwrap();
    let heading = window.debug_bounds("settings-heading").unwrap();
    assert_eq!(nav.left() - left, right - heading.right());
    assert_eq!(nav.top(), heading.top());
    assert!(nav.right() < heading.left());
    let total = nav.size.width + heading.size.width;
    assert!((nav.size.width - total * 0.3).abs() <= px(1.));
    let dark = element_bounds(window, "settings.theme.dark");
    let light = element_bounds(window, "settings.theme.light");
    assert_eq!(dark.top(), light.top());
    assert!(dark.right() < light.left() && light.right() < heading.right());
    assert!(light.size.height > px(100.));
}

fn assert_settings_platform(window: &mut VisualTestContext) {
    let version = axlauncher_core::desktop::settings::SettingsClient::os_version();
    window.update(|w, _| {
        let snapshots = axlauncher_ui::accessibility_snapshots(w);
        let version_id = axlauncher_ui::ElementId::from("settings-version");
        let launcher = snapshots
            .iter()
            .find(|node| node.path().last() == Some(&version_id))
            .and_then(|node| node.value())
            .unwrap();
        assert_eq!(launcher, concat!("Axolotl ", env!("CARGO_PKG_VERSION")));
        let id = axlauncher_ui::ElementId::from("settings-platform");
        let platform = snapshots
            .iter()
            .find(|node| node.path().last() == Some(&id))
            .and_then(|node| node.value())
            .unwrap();
        assert!(!platform.contains('·'));
        assert!(platform.to_lowercase().starts_with(std::env::consts::OS));
        if let Some(version) = version {
            assert!(platform.contains(&version));
        }
    });
}

#[test]
fn minecraft_roots_show_the_empty_message_only_without_registrations() -> gpui::Result<()> {
    use axlauncher_core::desktop::settings::SettingsRequest;
    let root = crate::test_tempfile::tempdir()?;
    let external = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let client = snapshot.settings.clone().unwrap();
    let app = TestAppContext::single();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| RootView::new(crate::Startup::from_snapshot(snapshot), window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    for id in ["navigate-settings", "settings.directories"] {
        let link = element_bounds(&mut window, id);
        click_point(&mut window, link.center());
    }
    element_bounds(&mut window, "add-minecraft-root");
    let check = |window: &mut VisualTestContext, empty| {
        window.update(|w, cx| {
            w.draw(cx).clear(cx);
            let text = crate::i18n::tr(cx, "settings.minecraft-roots.empty");
            let nodes = axlauncher_ui::accessibility_snapshots(w);
            assert_eq!(nodes.iter().any(|n| n.value() == Some(text)), empty);
        });
    };
    check(&mut window, true);
    let add = SettingsRequest::AddMinecraftRoot(external.path().to_owned());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let added = runtime.block_on(client.submit(add))?.unwrap();
    let registration = added.payload().snapshot().minecraft_roots().next().unwrap();
    window.update(|w, cx| {
        view.update(cx, |v, cx| v.apply_settings_commit(Some(&added), w, cx));
    });
    check(&mut window, false);
    app.run_until_parked();
    let remove = SettingsRequest::RemoveMinecraftRoot(registration.id());
    let removed = runtime.block_on(client.submit(remove))?.unwrap();
    window.update(|w, cx| {
        view.update(cx, |v, cx| v.apply_settings_commit(Some(&removed), w, cx));
    });
    check(&mut window, true);
    app.run_until_parked();
    app.quit();
    Ok(())
}

#[test]
fn download_limits_commit_on_confirmation_and_keep_the_latest_step() -> gpui::Result<()> {
    use axlauncher_core::desktop::settings::SettingsClient;
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data.clone()))?;
    let app = TestAppContext::single();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| RootView::new(crate::Startup::from_snapshot(snapshot), window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    for id in ["navigate-settings", "settings.network"] {
        let link = element_bounds(&mut window, id);
        click_point(&mut window, link.center());
    }
    assert!(find_element_bounds(&mut window, "save-download-limits").is_none());
    let connections = window.debug_bounds("download-connections").unwrap();
    let speed = window.debug_bounds("download-speed-limit").unwrap();
    window.update(|w, _| w.activate_window());
    app.run_until_parked();
    click_point(&mut window, connections.center());
    window.simulate_keystrokes("secondary-a 0 enter");
    element_bounds(&mut window, "download-limit-error");
    window.simulate_keystrokes("secondary-a 1 2");
    assert_ne!(
        SettingsClient::load(&data)?.download_connections().get(),
        12
    );
    window.simulate_keystrokes("enter");
    wait_for_limits(&app, &view, 12, 0);
    click_point(&mut window, speed.center());
    window.simulate_keystrokes("secondary-a 8 1 9 2");
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        let nodes = axlauncher_ui::accessibility_snapshots(w);
        assert!(nodes.iter().any(|n| n.value() == Some("8192")));
    });
    click_point(&mut window, connections.center());
    window.update(|w, cx| w.draw(cx).clear(cx));
    wait_for_limits(&app, &view, 12, 8192);
    let lock = data.lock_document(axlauncher_storage::Document::Settings)?;
    let plus = gpui::point(connections.right() - px(14.), connections.center().y);
    click_point(&mut window, plus);
    click_point(&mut window, plus);
    drop(lock);
    wait_for_limits(&app, &view, 14, 8192);
    let persisted = SettingsClient::load(&data)?;
    assert_eq!(persisted.download_connections().get(), 14);
    assert_eq!(persisted.download_speed_limit().unwrap().get(), 8192);
    app.quit();
    Ok(())
}

fn wait_for_limits(app: &TestAppContext, view: &Entity<RootView>, count: u32, bytes: u64) {
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        app.run_until_parked();
        let saved = app.read(|cx| view.read(cx).settings.clone().unwrap());
        if saved.download_connections().get() == count
            && saved.download_speed_limit().map_or(0, |v| v.get()) == bytes
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "expected {count} connections and {bytes} B/s, got {} and {:?}",
            saved.download_connections(),
            saved.download_speed_limit()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub(super) fn assert_settings_motion(app: &TestAppContext, window: &mut VisualTestContext) {
    use std::time::Duration;
    let clock = app.executor();
    let frame = |window: &mut VisualTestContext, ms| {
        clock.advance_clock(Duration::from_millis(ms));
        window.update(|w, cx| w.draw(cx).clear(cx));
        window.debug_bounds("settings-body").unwrap()
    };
    let rest = frame(window, 0);
    let heading = window.debug_bounds("settings-heading").unwrap();
    app.update(crate::enable_standard_balanced_motion);
    for (name, direction) in [("settings.network", 1.), ("settings.general", -1.)] {
        let link = element_bounds(window, name);
        click_point(window, link.center());
        frame(window, 0);
        let moving = frame(window, 60);
        assert_eq!(moving.left(), rest.left());
        assert!((moving.top() - rest.top()) * direction > px(0.));
        assert_eq!(window.debug_bounds("settings-heading").unwrap(), heading);
        assert_eq!(frame(window, 240), rest);
    }
    let launcher = element_bounds(window, "settings.launcher");
    let expanded = element_bounds(window, "settings.game").top();
    click_point(window, launcher.center());
    frame(window, 0);
    frame(window, 75);
    let midway = element_bounds(window, "settings.game").top();
    assert!(midway < expanded && midway > launcher.bottom());
    click_point(window, launcher.center());
    frame(window, 0);
    assert_eq!(element_bounds(window, "settings.game").top(), midway);
    frame(window, 650);
    assert_eq!(element_bounds(window, "settings.game").top(), expanded);
    app.update(|cx| {
        axlauncher_ui::mode::set_motion_preference(cx, axlauncher_mode::MotionPreference::Reduced);
    });
}

pub(super) fn assert_settings_search(window: &mut VisualTestContext, view: &Entity<RootView>) {
    let game = element_bounds(window, "settings.game");
    click_point(window, game.center());
    assert!(find_element_bounds(window, "settings.network").is_none());
    let search = element_bounds(window, "settings-search");
    click_point(window, search.center());
    for query in ["s a k u r a f r p", "s h i m u", "a c c o u n t"] {
        window.simulate_keystrokes(query);
        let first = element_bounds(window, "connections.sakura");
        let second = element_bounds(window, "connections.shimu");
        assert_eq!(first.right(), second.right());
        assert!(first.bottom() <= second.top());
        window.simulate_keystrokes("secondary-a backspace");
    }
    window.simulate_keystrokes("m a v e n");
    assert!(find_element_bounds(window, "settings.general").is_none());
    element_bounds(window, "download-speed-limit");
    window.simulate_keystrokes("secondary-a m o d p a c k");
    element_bounds(window, "download-content-source");
    window.simulate_keystrokes("z z");
    assert!(find_element_bounds(window, "download-speed-limit").is_none());
    window.simulate_keystrokes("secondary-a backspace");
    element_bounds(window, "settings.theme.dark");
    assert!(find_element_bounds(window, "settings.network").is_none());

    window.simulate_keystrokes("z z");
    assert!(find_element_bounds(window, "settings.theme.dark").is_none());
    view.update_in(window, |root, w, cx| {
        root.select_page(Page::Downloads, w, cx)
    });
    element_bounds(window, "downloads-empty");
    let limits = element_bounds(window, "download-limits");
    click_point(window, limits.center());
    element_bounds(window, "settings.network");
    element_bounds(window, "download-speed-limit");
}

pub(super) fn background_alpha(
    window: &mut VisualTestContext,
    bounds: gpui::Bounds<gpui::Pixels>,
) -> f32 {
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        window
            .painted_quads()
            .into_iter()
            .filter(|quad| quad.bounds == bounds.scale(window.scale_factor()))
            .filter_map(|quad| quad.background.as_solid())
            .map(|color| color.a)
            .fold(0., f32::max)
    })
}

pub(super) fn title_bounds(window: &mut VisualTestContext) -> gpui::Bounds<gpui::Pixels> {
    window.update(|window, cx| window.draw(cx).clear(cx));
    window.debug_bounds("page-title").unwrap()
}
