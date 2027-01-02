// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{
    fs,
    time::{Duration, Instant},
};

use axlauncher_core::desktop::instance_queries::InstanceArt;
use axlauncher_core::desktop::{
    bootstrap::{content_client, load_startup_with_events, modpack_client},
    events::{DesktopEvents, DesktopLifecycle},
};
use axlauncher_storage::DataDir;
use axlauncher_ui::{
    AnyWindowHandle, AppContext, ElementId, Palette, WindowOptions, accessibility_snapshots, kit,
};
use gpui::{TestAppContext, VisualTestContext};

use super::*;
use crate::Startup;

#[test]
fn creation_shows_the_directory_controls_before_any_roots_are_registered() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let app = TestAppContext::single();
    let options = SettingsSnapshot::download_options(None);
    let __events_27 = lifecycle.events();
    let (handle, form) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            cx.new(|cx| ProfileCreation::new(true, options, __events_27, window, cx))
        })
    })
    .unwrap();
    let mut window = VisualTestContext::from_window(handle, &app);
    window.run_until_parked();
    let (snapshots, default) = window.update(|window, cx| {
        window.draw(cx).clear(cx);
        (
            accessibility_snapshots(window),
            form.read(cx).destination.selected(cx),
        )
    });
    app.quit();
    assert!(default.is_none(), "the workspace is selected by default");
    for id in ["new-profile-destination", "new-profile-browse-directory"] {
        let id = ElementId::from(id);
        assert!(snapshots.iter().any(|node| node.path().contains(&id)));
    }
}

#[test]
fn a_directory_added_from_creation_is_registered_and_selected() {
    let fixture = Fixture::new();
    let mut window = VisualTestContext::from_window(fixture.window, &fixture.app);
    window.update(|win, cx| {
        let form = fixture.root.read(cx).profile_creation.clone();
        let name = form.read(cx).name.clone();
        name.update(cx, |input, cx| input.set_value("test/invalid", win, cx));
        assert_eq!(form.read(cx).name_error(cx), None);
    });
    let directory = fixture.scratch.path().join("external");
    fs::create_dir(&directory).unwrap();
    fixture.choose(directory);
    let selected = fixture.wait_for_directory_edit();
    let selected = selected.expect("the registered Minecraft directory is selected");
    assert!(selected.path().ends_with("external"));
    fixture.app.update(|cx| {
        let view = fixture.root.read(cx);
        assert_eq!(
            view.profile_creation.read(cx).name_error(cx),
            Some("instances.create.name.folder")
        );
        assert!(
            view.settings
                .as_ref()
                .unwrap()
                .minecraft_roots()
                .any(|root| root == &selected)
        );
    });
    fixture.app.quit();
}

#[test]
fn choosing_a_minecraft_root_clears_the_chosen_artwork() {
    let fixture = Fixture::new();
    let form = fixture
        .app
        .update(|cx| fixture.root.read(cx).profile_creation.clone());
    fixture.app.update(|cx| {
        form.update(cx, |form, cx| {
            form.seed_artwork_for_test(InstanceArt::Icon, "icon.png".into());
            form.seed_artwork_for_test(InstanceArt::Cover, "cover.png".into());
            cx.notify();
        });
    });
    let directory = fixture.scratch.path().join("external");
    fs::create_dir(&directory).unwrap();
    fixture.choose(directory);
    fixture.wait_for_directory_edit();
    fixture.app.update(|cx| {
        let form = fixture.root.read(cx).profile_creation.read(cx);
        assert!(form.artwork_source_for_test(InstanceArt::Icon).is_none());
        assert!(form.artwork_source_for_test(InstanceArt::Cover).is_none());
    });
    fixture.app.quit();
}

#[test]
fn a_stale_artwork_pick_cannot_restore_artwork_cleared_by_a_root_choice() {
    let fixture = Fixture::new();
    let form = fixture
        .app
        .update(|cx| fixture.root.read(cx).profile_creation.clone());
    let stale = fixture.app.update(|cx| {
        form.update(cx, |form, cx| {
            form.seed_artwork_for_test(InstanceArt::Icon, "icon.png".into());
            cx.notify();
            form.artwork_revision_for_test(InstanceArt::Icon)
        })
    });
    let directory = fixture.scratch.path().join("external");
    fs::create_dir(&directory).unwrap();
    fixture.choose(directory);
    fixture.wait_for_directory_edit();
    fixture.app.update(|cx| {
        form.update(cx, |form, cx| {
            form.apply_artwork_for_test(InstanceArt::Icon, stale, "stale.png".into(), cx);
            assert!(
                form.artwork_source_for_test(InstanceArt::Icon).is_none(),
                "the cleared slot rejects a pick from before the clear"
            );
            let current = form.artwork_revision_for_test(InstanceArt::Icon);
            form.apply_artwork_for_test(InstanceArt::Icon, current, "fresh.png".into(), cx);
            assert_eq!(
                form.artwork_source_for_test(InstanceArt::Icon),
                Some(&PathBuf::from("fresh.png"))
            );
        });
    });
    fixture.app.quit();
}

#[test]
fn a_creation_without_paths_releases_the_reserved_name() {
    use super::super::ProfileRequested;
    use axlauncher_core::desktop::data::GameSelection;
    use axlauncher_core::desktop::installation::CreationArtwork;

    let lifecycle = DesktopLifecycle::start().unwrap();
    let app = TestAppContext::single();
    let events = lifecycle.events();
    let startup = Startup {
        palette: Palette::Dark,
        mode: axlauncher_mode::ModeSource::default(),
        loaded: crate::Loaded {
            paths: None,
            settings: None,
            notice: None,
        },
        instances: Vec::new(),
        settings: None,
        modpacks: modpack_client(&events),
        content: content_client(&events),
        events,
    };
    let (_handle, root) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| RootView::new(startup, window, cx))
        })
    })
    .unwrap();
    app.update(|cx| {
        let form = root.read(cx).profile_creation.clone();
        let request = ProfileRequested {
            name: "1.20.1".into(),
            game: GameSelection::new("1.20.1"),
            root: None,
            artwork: CreationArtwork::default(),
            companions: Vec::new(),
        };
        form.update(cx, |form, _| {
            form.pending_names.push(request.name.clone());
        });
        root.update(cx, |view, cx| {
            view.create_profile(form.clone(), &request, cx)
        });
        assert!(
            form.read(cx).pending_names.is_empty(),
            "a creation that stops before requesting the install releases its name"
        );
    });
    app.quit();
}

struct Fixture {
    app: TestAppContext,
    window: AnyWindowHandle,
    root: Entity<RootView>,
    paths: DataRoot,
    _lifecycle: DesktopLifecycle,
    scratch: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let scratch = tempfile::tempdir().unwrap();
        let data = DataDir::isolated(scratch.path().join("data")).unwrap();
        let lifecycle = DesktopLifecycle::start().unwrap();
        let app = TestAppContext::single();
        let (window, root) = desktop_window(&app, &data, lifecycle.events());
        Self {
            app,
            window,
            root,
            paths: data.into(),
            _lifecycle: lifecycle,
            scratch,
        }
    }

    fn choose(&self, directory: PathBuf) {
        let mut window = VisualTestContext::from_window(self.window, &self.app);
        window.update(|window, cx| {
            submit_choice(&self.root, self.paths.clone(), directory, window, cx)
        });
    }

    fn wait_for_directory_edit(&self) -> Option<MinecraftRoot> {
        wait_for_edit(&self.app, &self.root)
    }
}

fn submit_choice(
    root: &Entity<RootView>,
    paths: DataRoot,
    directory: PathBuf,
    window: &mut Window,
    cx: &mut axlauncher_ui::App,
) {
    root.update(cx, |view, cx| {
        view.set_creation_directory_editing(true, cx);
        view.finish_creation_directory_choice(paths, Ok(Some(directory)), window, cx);
    });
}

fn wait_for_edit(app: &TestAppContext, root: &Entity<RootView>) -> Option<MinecraftRoot> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        app.run_until_parked();
        let (editing, selected) = app.update(|cx| {
            let form = root.read(cx).profile_creation.read(cx);
            (form.directory_editing, form.destination.selected(cx))
        });
        if !editing {
            return selected;
        }
        assert!(
            Instant::now() < deadline,
            "directory registration did not settle"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn desktop_window(
    app: &TestAppContext,
    data: &DataDir,
    events: DesktopEvents,
) -> (AnyWindowHandle, Entity<RootView>) {
    let (loaded, settings) = load_startup_with_events(data.clone(), &events);
    let startup = Startup {
        palette: Palette::Dark,
        mode: axlauncher_mode::ModeSource::default(),
        instances: crate::scan_instances(Some(data), loaded.settings.as_ref()),
        loaded,
        settings,
        modpacks: modpack_client(&events),
        content: content_client(&events),
        events,
    };
    axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| RootView::new(startup, window, cx))
        })
    })
    .unwrap()
}
