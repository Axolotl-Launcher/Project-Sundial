// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::io::Write;
use std::time::{Duration, Instant};

use axlauncher_core::desktop::settings::LauncherLanguage;
use axlauncher_mode::{Mode, MotionPreference};
use axlauncher_state::profile::{self, Game};
use axlauncher_storage::{DataDir, DataPath};
use axlauncher_ui::kit::base::test_support::ElementSnapshot;
use axlauncher_ui::{
    ElementId, ExternalPaths, Palette, Role, WindowExt, accessibility_snapshots, mode, px, size,
};
use gpui::{Bounds, Pixels, TestAppContext, VisualTestContext};

use crate::panel::home::home_window;

fn send_drop(window: &mut VisualTestContext, event: gpui::FileDropEvent) {
    window.update(|w, cx| {
        w.dispatch_event(gpui::PlatformInput::FileDrop(event), cx);
        w.draw(cx).clear(cx);
    });
    window.run_until_parked();
}

#[test]
fn external_drag_centers_the_square_and_clears_it_on_exit() -> gpui::Result<()> {
    let temp = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(temp.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut window, _view) = home_window(&app, crate::Startup::from_snapshot(snapshot))?;
    for (width, language, palette) in [
        (640., LauncherLanguage::SimplifiedChinese, Palette::Light),
        (1128., LauncherLanguage::English, Palette::Dark),
    ] {
        window.simulate_resize(size(px(width), px(640.)));
        window.update(|_, cx| {
            crate::i18n::set_language(language, cx);
            palette.apply(cx);
        });
        window.run_until_parked();
        assert!(window.debug_bounds("launcher-drop-square").is_none());
        send_drop(
            &mut window,
            gpui::FileDropEvent::Entered {
                position: gpui::point(px(60.), px(100.)),
                paths: ExternalPaths::default(),
            },
        );
        let square = window.debug_bounds("launcher-drop-square").unwrap();
        let label = window.debug_bounds("launcher-drop-label").unwrap();
        assert_eq!(square.size.width, square.size.height);
        assert_eq!(square.center(), gpui::point(px(width / 2.), px(320.)));
        assert!((label.center().x - square.center().x).abs() <= px(1.));
        assert!((label.center().y - square.center().y).abs() <= px(1.));
        let (quads, scale, viewport) =
            window.update(|w, _| (w.painted_quads(), w.scale_factor(), w.viewport_size()));
        assert!(
            quads
                .iter()
                .any(|quad| { quad.bounds == square.scale(scale) && quad.border_color.a > 0. })
        );
        assert!(quads.iter().any(|quad| {
            quad.bounds.size == viewport.scale(scale)
                && quad
                    .background
                    .as_solid()
                    .is_some_and(|color| color.a > 0. && color.a < 1.)
        }));
        send_drop(&mut window, gpui::FileDropEvent::Exited);
        assert!(window.debug_bounds("launcher-drop-square").is_none());
    }
    app.quit();
    Ok(())
}

#[test]
fn external_drag_animates_once_per_entry_and_respects_motion_settings() -> gpui::Result<()> {
    let temp = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(temp.path())?.with_isolated_accounts();
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut window, _view) = home_window(&app, crate::Startup::from_snapshot(snapshot))?;
    let enter = |window: &mut VisualTestContext| {
        send_drop(
            window,
            gpui::FileDropEvent::Entered {
                position: gpui::point(px(60.), px(100.)),
                paths: ExternalPaths::default(),
            },
        );
        window.debug_bounds("launcher-drop-square").unwrap()
    };
    app.update(crate::enable_standard_balanced_motion);
    let start = enter(&mut window);
    app.executor().advance_clock(Duration::from_millis(65));
    send_drop(
        &mut window,
        gpui::FileDropEvent::Pending {
            position: gpui::point(px(180.), px(150.)),
        },
    );
    let middle = window.debug_bounds("launcher-drop-square").unwrap();
    let alpha = window.update(|w, _| {
        w.painted_quads()
            .iter()
            .find(|q| q.bounds == middle.scale(w.scale_factor()) && q.border_color.a > 0.)
            .unwrap()
            .border_color
            .a
    });
    assert!(alpha > 0. && alpha < 1.);
    app.executor()
        .advance_clock(axlauncher_ui::motion::ENTER_DURATION);
    window.update(|w, cx| w.draw(cx).clear(cx));
    let end = window.debug_bounds("launcher-drop-square").unwrap();
    assert!(start.size.width < middle.size.width && middle.size.width < end.size.width);
    assert!((middle.center().x - end.center().x).abs() <= px(1.));
    assert!((middle.center().y - end.center().y).abs() <= px(1.));
    send_drop(&mut window, gpui::FileDropEvent::Exited);
    assert_eq!(enter(&mut window), start);
    send_drop(&mut window, gpui::FileDropEvent::Exited);
    app.update(crate::enable_reduced_motion);
    assert_eq!(enter(&mut window), end);
    send_drop(&mut window, gpui::FileDropEvent::Exited);
    set_review_motion(&mut window, Mode::Performance, false);
    assert_eq!(enter(&mut window), end);
    send_drop(&mut window, gpui::FileDropEvent::Exited);
    app.quit();
    Ok(())
}

fn click_review(window: &mut VisualTestContext, id: impl Into<ElementId>) {
    let id = id.into();
    let center = window.update(|w, cx| {
        w.draw(cx).clear(cx);
        accessibility_snapshots(w)
            .into_iter()
            .find(|node| node.path().contains(&id))
            .unwrap()
            .bounds()
            .center()
    });
    window.simulate_click(center, gpui::Modifiers::default());
    window.run_until_parked();
}

fn drop_launcher(window: &mut VisualTestContext, source: &std::path::Path) {
    let position = gpui::point(px(150.), px(200.));
    send_drop(
        window,
        gpui::FileDropEvent::Entered {
            position,
            paths: ExternalPaths([source.to_owned()].into_iter().collect()),
        },
    );
    send_drop(window, gpui::FileDropEvent::Submit { position });
    assert!(window.debug_bounds("launcher-drop-square").is_none());
    wait_for_review(window);
}

#[test]
fn launcher_drop_preserves_the_selection_and_marks_previously_imported_instances()
-> gpui::Result<()> {
    let temp = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(temp.path().join("data"))?.with_isolated_accounts();
    let source = temp.path().join("HMCL-3.6.jar");
    std::fs::write(&source, [])?;
    let root = temp.path().join(".minecraft");
    for name in ["Meadow", "Valley"] {
        let version = root.join("versions").join(name);
        std::fs::create_dir_all(&version)?;
        std::fs::write(
            version.join(format!("{name}.json")),
            format!(r#"{{"id":"{name}"}}"#),
        )?;
    }
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data.clone()))?;
    let app = TestAppContext::single();
    let (mut window, view) = home_window(&app, crate::Startup::from_snapshot(snapshot))?;
    drop_launcher(&mut window, &source);
    click_review(&mut window, ("launcher-instance", 0usize));
    click_review(&mut window, "launcher-cancel");
    assert_eq!(
        axlauncher_state::locations::load_locations(&data)?
            .minecraft_roots()
            .len(),
        0
    );
    drop_launcher(&mut window, &source);
    click_review(&mut window, ("launcher-instance", 0usize));
    click_review(&mut window, "launcher-import");
    wait_for_import(&app, &mut window, &view, false);
    let saved = axlauncher_state::locations::load_locations(&data)?;
    assert_eq!(saved.minecraft_roots().len(), 1);
    let registered = saved.minecraft_roots().next().unwrap();
    assert_eq!(
        registered.path(),
        axlauncher_storage::canonical_game_path(&root)?
    );
    assert!(registered.includes("Meadow") && !registered.includes("Valley"));
    drop_launcher(&mut window, &source);
    check_imported_rows(&mut window);
    click_review(&mut window, ("launcher-group", 0usize));
    click_review(&mut window, "launcher-import");
    wait_for_import(&app, &mut window, &view, true);
    assert!(root.join("versions/Meadow/Meadow.json").is_file());
    assert!(source.is_file());
    app.quit();
    Ok(())
}

fn check_imported_rows(window: &mut VisualTestContext) {
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        let nodes = accessibility_snapshots(w);
        let row = |name| {
            nodes
                .iter()
                .find(|node| node.role() == Some(Role::CheckBox) && node.label() == Some(name))
                .unwrap()
        };
        assert_eq!(row("Meadow").disabled(), Some(true));
        assert_eq!(row("Meadow").checked(), Some(true));
        assert_ne!(row("Valley").disabled(), Some(true));
        assert_eq!(row("Valley").checked(), Some(false));
        assert!(nodes.iter().any(
            |node| node.path().contains(&ElementId::from("launcher-import"))
                && node.disabled() == Some(true)
        ));
    });
}

fn wait_for_import(
    app: &TestAppContext,
    window: &mut VisualTestContext,
    view: &gpui::Entity<super::RootView>,
    valley: bool,
) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        window.run_until_parked();
        if app.read(|cx| {
            let view = view.read(cx);
            view.instances_page_is_open()
                && view
                    .instances
                    .entries()
                    .any(|entry| entry.name() == "Meadow")
                && view
                    .instances
                    .entries()
                    .any(|entry| entry.name() == "Valley")
                    == valley
        }) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "native instances were not discovered"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn wait_for_review(window: &mut VisualTestContext) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        window.run_until_parked();
        if window.update(|w, cx| w.has_active_dialog(cx)) {
            return;
        }
        assert!(Instant::now() < deadline, "drop review did not open");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn action_bounds(nodes: &[ElementSnapshot], name: &'static str, label: &str) -> Bounds<Pixels> {
    let id = ElementId::from(name);
    let button = nodes
        .iter()
        .find(|node| node.role() == Some(Role::Button) && node.path().contains(&id))
        .unwrap_or_else(|| panic!("missing review action {name}"));
    assert_eq!(button.label(), Some(label), "{name}");
    assert_ne!(button.disabled(), Some(true), "{name}");
    button.bounds()
}

fn set_review_motion(window: &mut VisualTestContext, current: Mode, animated: bool) {
    window.update(|_, cx| {
        mode::set_motion_preference(cx, MotionPreference::Standard);
        mode::set_mode(cx, current);
        assert_eq!(mode::animation_enabled(cx), animated);
    });
}

fn check_actions(window: &mut VisualTestContext, language: LauncherLanguage, width: f32) {
    window.simulate_resize(size(px(width), px(640.)));
    window.run_until_parked();
    let (cancel, import) = window.update(|w, cx| {
        w.draw(cx).clear(cx);
        assert!(w.has_active_dialog(cx));
        let nodes = accessibility_snapshots(w);
        (
            action_bounds(
                &nodes,
                "drop-cancel",
                crate::i18n::text(language, "modpacks.cancel"),
            ),
            action_bounds(
                &nodes,
                "drop-import",
                crate::i18n::text(language, "drop.start"),
            ),
        )
    });
    assert!(cancel.left() >= px(0.) && cancel.right() <= import.left());
    assert!(import.right() <= px(width));
    for bounds in [cancel, import] {
        assert!(bounds.top() >= px(0.) && bounds.bottom() <= px(640.));
        assert!(bounds.size.width > px(0.) && bounds.size.height > px(0.));
    }
}

fn archive(path: &std::path::Path, entry: &str, body: &[u8]) -> gpui::Result<()> {
    let mut archive = zip::ZipWriter::new(std::fs::File::create(path)?);
    archive.start_file(entry, zip::write::SimpleFileOptions::default())?;
    archive.write_all(body)?;
    archive.finish()?;
    Ok(())
}

#[test]
fn pack_only_and_mixed_drops_review_every_pack_once() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    profile::create(data.path(DataPath::Profiles), "Meadow", Game::new("1.21.1"))?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut window, view) = home_window(&app, crate::Startup::from_snapshot(snapshot))?;
    let packs = ["a.mrpack", "b.mrpack"].map(|name| root.path().join(name));
    let index = br#"{"formatVersion":1,"game":"minecraft","name":"Pack","versionId":"1","dependencies":{"minecraft":"1.21.1"},"files":[]}"#;
    for path in &packs {
        archive(path, "modrinth.index.json", index)?;
    }
    let jar = root.path().join("lantern.jar");
    archive(&jar, "fabric.mod.json", br#"{"id":"lantern"}"#)?;
    for mixed in [false, true] {
        let extra = mixed.then_some(jar.clone());
        let paths = ExternalPaths(packs.iter().cloned().chain(extra).collect());
        window.update(|w, cx| view.update(cx, |view, cx| view.receive_drop(&paths, w, cx)));
        wait_for_review(&mut window);
        if mixed {
            click_review(&mut window, "drop-import");
        }
        click_review(&mut window, "modpack-import-cancel");
        click_review(&mut window, "modpack-import-cancel");
        assert!(!window.update(|w, cx| w.has_active_dialog(cx)));
    }
    app.quit();
    Ok(())
}

#[test]
fn drop_review_keeps_both_actions_visible_when_resized() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    profile::create(data.path(DataPath::Profiles), "Meadow", Game::new("1.21.1"))?;
    let source = root.path().join("lantern.jar");
    archive(&source, "fabric.mod.json", br#"{"id":"lantern"}"#)?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut window, view) = home_window(&app, crate::Startup::from_snapshot(snapshot))?;
    let paths = ExternalPaths([source].into_iter().collect());
    window.update(|w, cx| view.update(cx, |view, cx| view.receive_drop(&paths, w, cx)));
    wait_for_review(&mut window);
    for (language, palette) in [
        (LauncherLanguage::English, Palette::Light),
        (LauncherLanguage::English, Palette::Dark),
        (LauncherLanguage::SimplifiedChinese, Palette::Light),
        (LauncherLanguage::SimplifiedChinese, Palette::Dark),
    ] {
        window.update(|_, cx| {
            crate::i18n::set_language(language, cx);
            palette.apply(cx);
        });
        for (current, animated) in [(Mode::Performance, false), (Mode::Balanced, true)] {
            set_review_motion(&mut window, current, animated);
            check_actions(&mut window, language, 640.);
            check_actions(&mut window, language, 1128.);
        }
    }
    app.quit();
    Ok(())
}
