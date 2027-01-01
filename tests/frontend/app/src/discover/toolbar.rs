// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::content_catalog::{ProjectKind, Provider, SearchScope};
use axlauncher_core::desktop::events::DesktopLifecycle;
use axlauncher_core::desktop::settings::LauncherLanguage;
use axlauncher_ui::{
    ElementId, Palette, Pixels, WindowOptions, accessibility_snapshots, kit, size,
};
use gpui::{TestAppContext, VisualTestContext};

#[test]
fn each_source_toggle_preserves_a_nonempty_selection_and_isolates_bbsmc() {
    use super::super::scope::toggled_scope;
    use Provider::{BbsMc, CurseForge, Modrinth};
    use SearchScope::{All, Only, Primary};
    let dual = [Only(CurseForge), Only(Modrinth), Only(BbsMc)];
    for (scope, expected) in [
        (Primary, dual),
        (All, [Only(CurseForge), Only(Modrinth), Primary]),
        (Only(Modrinth), [Only(Modrinth), Primary, Only(BbsMc)]),
        (Only(CurseForge), [Primary, Only(CurseForge), Only(BbsMc)]),
        (Only(BbsMc), [Only(Modrinth), Only(CurseForge), Primary]),
    ] {
        let next = [Modrinth, CurseForge, BbsMc].map(|provider| toggled_scope(scope, provider));
        assert_eq!(next, expected);
    }
}

#[test]
fn instance_menu_and_commit_use_the_same_destination_rules() {
    use super::super::target::{accepts_target, destination_kind};
    use ProjectKind::{DataPack, Mod, Modpack, ResourcePack, Shader};
    for kind in [Modpack, Mod] {
        assert_eq!(destination_kind(kind), Mod);
        assert!(!accepts_target(kind, "vanilla"));
        assert!(accepts_target(kind, "fabric"));
    }
    for kind in [ResourcePack, DataPack, Shader] {
        assert_eq!(destination_kind(kind), kind);
        assert!(accepts_target(kind, "vanilla"));
    }
}

#[test]
fn result_labels_show_grouped_totals_and_distinguish_estimates() {
    let app = TestAppContext::single();
    for (language, kind) in [
        (LauncherLanguage::SimplifiedChinese, "模组"),
        (LauncherLanguage::English, "Mod"),
    ] {
        app.update(|cx| {
            crate::i18n::set_language(language, cx);
            let exact = count_label(kind, 19_388, false, cx);
            assert!(exact.contains(kind));
            assert!(exact.contains("19,388"));
            assert!(!exact.contains(['≈', '/']));
            assert!(count_label(kind, 1_019_388, true, cx).contains("≈1,019,388"));
            assert!(count_label(kind, 0, false, cx).contains('0'));
        });
    }
    app.quit();
}

#[test]
fn automatic_sort_displays_downloads_only_without_a_query() {
    assert_eq!(
        displayed_order(SearchOrder::Automatic, " "),
        SearchOrder::Downloads
    );
    assert_eq!(
        displayed_order(SearchOrder::Automatic, "iris"),
        SearchOrder::Automatic
    );
    for (order, _) in sort_options().filter(|(order, _)| *order != SearchOrder::Automatic) {
        assert_eq!(displayed_order(order, ""), order);
    }
}

#[test]
fn browser_targets_the_selected_catalog_and_encodes_the_search_term() {
    use more::catalog_url;
    assert_eq!(
        catalog_url(SearchScope::Primary, ProjectKind::Modpack, "A & B#"),
        "https://modrinth.com/modpacks?q=A+%26+B%23"
    );
    assert_eq!(
        catalog_url(SearchScope::Primary, ProjectKind::World, ""),
        "https://www.curseforge.com/minecraft/search?class=worlds"
    );
    assert_eq!(
        catalog_url(
            SearchScope::Only(Provider::CurseForge),
            ProjectKind::ResourcePack,
            "sky"
        ),
        "https://www.curseforge.com/minecraft/search?class=texture-packs&search=sky"
    );
    assert_eq!(
        catalog_url(SearchScope::Only(Provider::BbsMc), ProjectKind::Modpack, ""),
        "https://bbsmc.net/modpacks"
    );
}

pub(super) fn bounds(window: &mut VisualTestContext, name: &'static str) -> gpui::Bounds<Pixels> {
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
        let id = ElementId::from(name);
        accessibility_snapshots(window)
            .into_iter()
            .find(|node| node.path().contains(&id))
            .unwrap_or_else(|| panic!("missing toolbar control {name}"))
            .bounds()
    })
}

fn click(window: &mut VisualTestContext, name: &'static str) {
    let button = bounds(window, name);
    window.simulate_click(button.center(), gpui::Modifiers::default());
}

#[test]
fn toolbar_switches_layout_and_density_without_submitting_a_search() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start()?;
    let events = lifecycle.events();
    let (handle, discover) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Light.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            super::super::tests::test_discover(events, window, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(840.), px(600.)));
    let source = bounds(&mut window, "catalog-source");
    let target = bounds(&mut window, "discover-target");
    let sort = bounds(&mut window, "catalog-sort");
    let more = bounds(&mut window, "catalog-more");
    assert_eq!(source.size, size(px(88.), px(46.)));
    assert_eq!(source.top(), target.top());
    assert_eq!(source.bottom(), target.bottom());
    assert!(source.bottom() < sort.top());
    assert_eq!(sort.center().y, more.center().y);
    click(&mut window, "discover.layout.list");
    click(&mut window, "catalog-more");
    click(&mut window, "discover.density.compact");
    app.read(|cx| {
        let view = discover.read(cx);
        assert!(view.presentation.layout() == ResultLayout::List);
        assert!(view.presentation.compact());
        assert!(view.request.is_none());
    });
    click(&mut window, "discover.density.comfortable");
    window.simulate_keystrokes("escape");
    click(&mut window, "discover.layout.grid");
    app.read(|cx| {
        let view = discover.read(cx);
        assert!(view.presentation.layout() == ResultLayout::Grid);
        assert!(!view.presentation.compact());
    });
    click(&mut window, "catalog-sort");
    click(&mut window, "discover.sort.updated");
    app.read(|cx| assert_eq!(discover.read(cx).order, SearchOrder::Updated));
    app.quit();
    Ok(())
}
