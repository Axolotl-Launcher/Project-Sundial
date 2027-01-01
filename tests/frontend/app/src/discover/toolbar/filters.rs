use axlauncher_core::desktop::events::DesktopLifecycle;
use axlauncher_ui::{Palette, WindowOptions, kit, px, size};
use gpui::{Modifiers, TestAppContext, VisualTestContext};

use super::*;
use crate::discover::tests::test_discover;

#[test]
fn filters_only_send_choices_for_the_active_kind_and_target() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start()?;
    let events = lifecycle.events();
    let (_, discover) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Light.install(cx);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            test_discover(events, window, cx)
        })
    })?;
    app.update(|cx| {
        discover.update(cx, |view, cx| {
            assert_eq!(view.catalog_filters(cx), SearchFilters::default());
            view.filters
                .versions
                .update(cx, |menu, _| menu.selected = Some("1.20.1".into()));
            view.filters.loader = Some("quilt");
            view.filters.tags.fill(true);
            let filters = &view.filters;
            let pack = filters.query(ProjectKind::Modpack, false, cx);
            assert_eq!(pack.version.as_deref(), Some("1.20.1"));
            assert_eq!(pack.loader, Some("quilt"));
            assert_eq!(pack.tags, TAGS.map(|(slug, _)| slug));
            let mods = filters.query(ProjectKind::Mod, false, cx);
            assert_eq!(
                mods.tags,
                ["adventure", "technology", "magic", "optimization"]
            );
            assert_eq!(mods.loader, Some("quilt"));
            let bound = filters.query(ProjectKind::Mod, true, cx);
            assert_eq!(
                bound,
                SearchFilters {
                    tags: mods.tags,
                    ..SearchFilters::default()
                }
            );
            let resources = filters.query(ProjectKind::ResourcePack, false, cx);
            assert_eq!(resources.tags, ["combat"]);
            assert_eq!(resources.loader, None);
            assert_version_only(filters, &pack, cx);
            assert_eq!(filters.query(ProjectKind::Modpack, false, cx), pack);
        });
    });
    app.quit();
    Ok(())
}

fn assert_version_only(filters: &Filters, pack: &SearchFilters, cx: &App) {
    for kind in [
        ProjectKind::Shader,
        ProjectKind::DataPack,
        ProjectKind::Plugin,
        ProjectKind::World,
    ] {
        let query = filters.query(kind, false, cx);
        assert!(query.tags.is_empty());
        assert_eq!(query.loader, None);
        assert_eq!(query.version, pack.version);
    }
}

#[test]
fn narrow_windows_keep_all_tags_available_without_a_second_row() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start()?;
    let events = lifecycle.events();
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            test_discover(events, window, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    for width in [1280., 1128., 900., 800., 720., 640., 680.] {
        window.simulate_resize(size(px(width), px(680.)));
        window.update(|window, cx| window.draw(cx).clear(cx));
        let version = window.debug_bounds("discover-version-filter").unwrap();
        let loader = window.debug_bounds("discover-loader-filter").unwrap();
        let tags = window.debug_bounds("discover-all-tags").unwrap();
        assert_eq!(version.size.height, CONTROL_HEIGHT);
        assert_eq!(version.origin.y, loader.origin.y);
        assert_eq!(version.origin.y, tags.origin.y, "filter row at {width}");
        assert!(tags.right() <= px(width));
        if width >= 900. {
            let sort = super::super::tests::bounds(&mut window, "catalog-sort");
            assert_eq!(sort.center().y, tags.center().y);
            assert!(tags.right() <= sort.left());
        }
    }
    let tags = window.debug_bounds("discover-all-tags").unwrap();
    window.simulate_click(tags.center(), Modifiers::default());
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let nodes = axlauncher_ui::accessibility_snapshots(window);
        for (_, key) in TAGS {
            assert!(
                nodes
                    .iter()
                    .any(|node| node.role() == Some(gpui::Role::CheckBox)
                        && node.label() == Some(tr(cx, key)))
            );
        }
    });
    app.quit();
    Ok(())
}
