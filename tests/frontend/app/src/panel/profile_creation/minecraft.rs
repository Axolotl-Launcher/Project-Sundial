// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::choices::VersionCategory;
use super::super::{CatalogStatus, ProfileRequested};
use super::{LauncherLanguage, MinecraftCatalog, ProfileCreation, choices, initial_value};
use axlauncher_core::desktop::{
    events::DesktopLifecycle, installation::CompanionMod, settings::SettingsSnapshot,
};
use axlauncher_ui::{
    AppContext, ElementId, Entity, Palette, SelectDelegate, SelectItem, SharedString, WindowExt,
    WindowOptions, accessibility_snapshots, kit, px, size,
};
use gpui::{Modifiers, TestAppContext, VisualTestContext};

fn catalog() -> MinecraftCatalog {
    MinecraftCatalog::new(
        "26.3".into(),
        [
            ("26.4-rc-1", "snapshot"),
            ("26.3", "release"),
            ("1.20.1", "release"),
        ]
        .into_iter()
        .map(|(id, kind)| (id.to_owned(), kind.to_owned())),
    )
}

#[test]
fn rebuilding_choices_translates_labels_without_changing_version_ids() {
    let catalog = catalog();
    for (language, release, candidate) in [
        (LauncherLanguage::English, "Release", "Release Candidate"),
        (LauncherLanguage::SimplifiedChinese, "发行版", "发布候选版"),
        (LauncherLanguage::English, "Release", "Release Candidate"),
    ] {
        let items = choices(&catalog, language);
        for (id, category) in [("26.3", release), ("26.4-rc-1", candidate)] {
            let index = items.position(&SharedString::from(id)).unwrap();
            let choice = items.item(index).unwrap();
            assert_eq!(choice.title().as_ref(), format!("{id} · {category}"));
            assert_eq!(choice.value().as_ref(), id);
        }
    }
}

#[test]
fn a_catalog_response_uses_the_manual_game_before_the_latest_release() {
    let catalog = catalog();
    let items = choices(&catalog, LauncherLanguage::English);
    for (entered, expected, listed) in [
        ("", "26.3", true),
        (" 1.20.1 ", "1.20.1", true),
        ("unknown", "unknown", false),
    ] {
        let selected = initial_value(&catalog, entered);
        assert_eq!(selected.as_ref(), expected);
        assert_eq!(items.position(&selected).is_some(), listed);
    }
}

fn click(window: &mut VisualTestContext, name: &'static str) {
    let target = window.update(|win, cx| {
        win.draw(cx).clear(cx);
        accessibility_snapshots(win)
            .into_iter()
            .find(|node| node.path().last() == Some(&ElementId::from(name)))
            .unwrap_or_else(|| panic!("missing {name}"))
            .bounds()
    });
    window.simulate_click(target.center(), Modifiers::default());
    window.run_until_parked();
}

fn set_release_category(
    form: &Entity<ProfileCreation>,
    window: &mut axlauncher_ui::Window,
    cx: &mut axlauncher_ui::App,
) {
    let category = VersionCategory::Release;
    form.update(cx, |form, cx| {
        form.set_version_category(category, window, cx)
    });
}

fn with_catalog(
    check: impl FnOnce(&TestAppContext, &mut VisualTestContext, Entity<ProfileCreation>),
) -> gpui::Result<()> {
    let lifecycle = DesktopLifecycle::start()?;
    let app = TestAppContext::single();
    let events = lifecycle.events();
    let open = move |window: &mut axlauncher_ui::Window, cx: &mut axlauncher_ui::App| {
        cx.new(|cx| {
            let options = SettingsSnapshot::download_options(None);
            let mut form = ProfileCreation::empty(true, options, events, window, cx);
            form.set_minecraft_versions(Ok(catalog()), window, cx);
            form
        })
    };
    let (handle, form) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, open)
    })?;
    drop(lifecycle);
    let mut window = VisualTestContext::from_window(handle, &app);
    check(&app, &mut window, form);
    app.quit();
    Ok(())
}

#[test]
fn browsing_filters_without_changing_the_game_until_the_user_selects() -> gpui::Result<()> {
    with_catalog(|app, window, form| {
        let selected = || {
            app.read(|cx| form.read(cx).game_selection(cx).unwrap())
                .minecraft()
                .to_owned()
        };
        for width in [1128., 720.] {
            window.simulate_resize(size(px(width), px(560.)));
            window.update(|win, cx| win.draw(cx).clear(cx));
            let list = window.debug_bounds("creation-version-list").unwrap();
            let config = window.debug_bounds("creation-configuration").unwrap();
            assert!(
                list.size.height > px(150.) && list.right() < config.left(),
                "{list:?} {config:?}"
            );
        }
        assert_eq!(selected(), "26.3");
        click(window, "creation-version-1.20.1");
        assert_eq!(selected(), "1.20.1");
        assert!(window.debug_bounds("creation-version-category").is_some());
        window.update(|win, cx| set_release_category(&form, win, cx));
        window.run_until_parked();
        assert_eq!(selected(), "1.20.1");
        let search = window.debug_bounds("creation-version-search").unwrap();
        window.simulate_click(search.center(), Modifiers::default());
        window.simulate_keystrokes("up");
        assert_eq!(selected(), "26.3");
        window.simulate_keystrokes("1 . 2 0");
        assert_eq!(selected(), "26.3");
        window.simulate_keystrokes("down up");
        assert_eq!(selected(), "26.3");
        window.simulate_keystrokes("enter");
        assert_eq!(selected(), "1.20.1");
        click(window, "new-profile-version-mode");
        assert_eq!(selected(), "1.20.1");
        click(window, "new-profile-version-mode");
        assert_eq!(selected(), "1.20.1");
    })
}

fn check_catalog_retry(
    window: &mut VisualTestContext,
    form: &Entity<ProfileCreation>,
    result: Result<MinecraftCatalog, String>,
) {
    window.update(|win, cx| {
        form.update(cx, |editor, cx| {
            editor.set_minecraft_versions(result, win, cx)
        });
    });
    click(window, "minecraft-versions-retry");
    form.read_with(window, |editor, _| match &editor.minecraft_status {
        CatalogStatus::Loading => {}
        CatalogStatus::Failed(error) => assert_ne!(error, "offline"),
        _ => panic!("retry did not start a new request"),
    });
}

#[test]
fn retry_is_available_after_an_empty_or_failed_catalog() -> gpui::Result<()> {
    with_catalog(|_, window, form| {
        window.simulate_resize(size(px(720.), px(560.)));
        let empty = MinecraftCatalog::new(String::new(), std::iter::empty());
        check_catalog_retry(window, &form, Ok(empty));
        check_catalog_retry(window, &form, Err("offline".to_owned()));
    })
}

#[test]
fn each_changed_selection_restarts_the_loader_catalog_once() -> gpui::Result<()> {
    with_catalog(|app, window, form| {
        window.simulate_resize(size(px(1080.), px(820.)));
        let revision = || app.read(|cx| form.read(cx).loader_catalog.revision);
        let initial = revision();
        click(window, "creation-loader-fabric");
        assert_eq!(revision(), initial + 1);
        click(window, "creation-version-1.20.1");
        assert_eq!(revision(), initial + 2);
        click(window, "creation-version-1.20.1");
        click(window, "creation-loader-fabric");
        assert_eq!(revision(), initial + 2);
    })
}

#[test]
fn manual_loader_and_workspace_name_reach_the_create_request() -> gpui::Result<()> {
    with_catalog(|app, window, form| {
        window.simulate_resize(size(px(1080.), px(820.)));
        let (send, receive) = std::sync::mpsc::channel();
        let record = move |_: Entity<ProfileCreation>,
                           request: &ProfileRequested,
                           _: &mut axlauncher_ui::App| {
            send.send((
                request.name.clone(),
                request.game.clone(),
                request.root.clone(),
            ))
            .unwrap();
        };
        let _subscription = app.update(|cx| cx.subscribe(&form, record));
        click(window, "new-profile-create");
        assert!(receive.try_recv().is_err());
        click(window, "new-profile-version-mode");
        click(window, "creation-loader-fabric");
        window.update(|win, cx| {
            let editor = form.read(cx);
            let name = editor.name.clone();
            let build = editor.manual_build.clone();
            name.update(cx, |input, cx| input.set_value("test/invalid", win, cx));
            build.update(cx, |input, cx| input.set_value("0.16.14", win, cx));
        });
        click(window, "new-profile-create");
        let (name, game, root) = receive.try_recv().unwrap();
        assert_eq!(name, "test/invalid");
        assert_eq!(game.minecraft(), "26.3");
        assert_eq!(game.loader(), Some(("fabric", Some("0.16.14"))));
        assert!(root.is_none());
        assert!(receive.try_recv().is_err());
        click(window, "creation-loader-forge");
        let game = app.read(|cx| form.read(cx).game_selection(cx).unwrap());
        assert_eq!(game.loader(), Some(("forge", None)));
    })
}

#[test]
fn choosing_fabric_offers_fabric_api_until_another_loader_is_chosen() -> gpui::Result<()> {
    with_catalog(|app, window, form| {
        click(window, "creation-version-1.20.1");
        click(window, "creation-loader-fabric");
        app.read(|cx| {
            assert_eq!(form.read(cx).companions(cx), vec![CompanionMod::FabricApi]);
        });
        click(window, "creation-loader-forge");
        app.read(|cx| {
            assert!(form.read(cx).companions(cx).is_empty());
        });
    })
}

#[test]
fn the_name_follows_the_selected_version_and_loader() -> gpui::Result<()> {
    with_catalog(|app, window, form| {
        click(window, "creation-version-1.20.1");
        app.read(|cx| assert_eq!(form.read(cx).name.read(cx).value().as_ref(), "1.20.1"));
        click(window, "creation-loader-fabric");
        app.read(|cx| {
            assert_eq!(
                form.read(cx).name.read(cx).value().as_ref(),
                "1.20.1 Fabric"
            )
        });
    })
}

#[test]
fn creating_an_instance_keeps_the_form_ready_for_the_next_name() -> gpui::Result<()> {
    with_catalog(|app, window, form| {
        let (send, receive) = std::sync::mpsc::channel();
        let record = move |_: Entity<ProfileCreation>,
                           request: &ProfileRequested,
                           _: &mut axlauncher_ui::App| {
            send.send(request.name.clone()).unwrap();
        };
        let _subscription = app.update(|cx| cx.subscribe(&form, record));
        click(window, "creation-version-1.20.1");
        click(window, "new-profile-create");
        assert_eq!(receive.try_recv().unwrap(), "1.20.1");
        assert_eq!(
            window.update(|window, cx| window.notifications(cx).len()),
            1,
            "the started creation is announced"
        );
        app.read(|cx| {
            let form = form.read(cx);
            assert_eq!(form.name.read(cx).value().as_ref(), "1.20.1 2");
            assert!(
                !form.disabled(),
                "the form stays ready for another instance"
            );
        });
        click(window, "new-profile-create");
        assert_eq!(receive.try_recv().unwrap(), "1.20.1 2");
        assert_eq!(
            window.update(|window, cx| window.notifications(cx).len()),
            2
        );
    })
}

#[test]
fn a_typed_manual_version_updates_the_generated_name() -> gpui::Result<()> {
    with_catalog(|app, window, form| {
        window.simulate_resize(size(px(1080.), px(820.)));
        click(window, "new-profile-version-mode");
        window.update(|win, cx| {
            let manual = form.read(cx).manual_game.clone();
            manual.update(cx, |input, cx| input.set_value("", win, cx));
        });
        window.simulate_input("1.20.1");
        window.run_until_parked();
        app.read(|cx| assert_eq!(form.read(cx).name.read(cx).value().as_ref(), "1.20.1"));
        window.update(|win, cx| {
            let manual = form.read(cx).manual_game.clone();
            manual.update(cx, |input, cx| input.set_value("", win, cx));
        });
        window.simulate_input("1.21");
        window.run_until_parked();
        app.read(|cx| assert_eq!(form.read(cx).name.read(cx).value().as_ref(), "1.21"));
    })
}

#[test]
fn a_released_name_is_generated_again_after_a_failure() -> gpui::Result<()> {
    with_catalog(|app, window, form| {
        let (send, receive) = std::sync::mpsc::channel();
        let record = move |_: Entity<ProfileCreation>,
                           request: &ProfileRequested,
                           _: &mut axlauncher_ui::App| {
            send.send(request.name.clone()).unwrap();
        };
        let _subscription = app.update(|cx| cx.subscribe(&form, record));
        click(window, "creation-version-1.20.1");
        click(window, "new-profile-create");
        assert_eq!(receive.try_recv().unwrap(), "1.20.1");
        app.update(|cx| form.update(cx, |form, cx| form.release_name("1.20.1", cx)));
        window.update(|win, cx| {
            let name = form.read(cx).name.clone();
            name.update(cx, |input, cx| input.set_value("1.20.1", win, cx));
        });
        click(window, "new-profile-create");
        assert_eq!(receive.try_recv().unwrap(), "1.20.1");
        app.read(|cx| assert_eq!(form.read(cx).name.read(cx).value().as_ref(), "1.20.1 2"));
    })
}

#[test]
fn a_name_released_while_creating_is_generated_again() -> gpui::Result<()> {
    with_catalog(|app, window, form| {
        let releasing = form.clone();
        let _subscription = app.update(|cx| {
            cx.subscribe(
                &form,
                move |_: Entity<ProfileCreation>,
                      request: &ProfileRequested,
                      cx: &mut axlauncher_ui::App| {
                    let name = request.name.clone();
                    releasing.update(cx, |form, cx| form.release_name(&name, cx));
                },
            )
        });
        click(window, "creation-version-1.20.1");
        click(window, "new-profile-create");
        app.read(|cx| {
            assert_eq!(
                form.read(cx).name.read(cx).value().as_ref(),
                "1.20.1",
                "a name released during the request is free for the next creation"
            );
        });
    })
}
