// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{click_review, home_window, send_drop, wait_for_review};
use axlauncher_storage::DataDir;
use axlauncher_ui::{ElementId, ExternalPaths, Role, WindowExt, accessibility_snapshots, px, size};
use gpui::{FileDropEvent, TestAppContext, VisualTestContext, point};
use std::{
    io::Write,
    path::{Path, PathBuf},
};

fn pack(root: &Path, name: &str) -> gpui::Result<PathBuf> {
    let path = root.join(format!("{name}.mrpack"));
    let mut archive = zip::ZipWriter::new(std::fs::File::create(&path)?);
    archive.start_file(
        "modrinth.index.json",
        zip::write::SimpleFileOptions::default(),
    )?;
    let index = serde_json::json!({
        "formatVersion":1,"game":"minecraft","name":name,"versionId":"1",
        "dependencies":{"minecraft":"1.21.1"},"files":[]
    });
    archive.write_all(index.to_string().as_bytes())?;
    archive.finish()?;
    Ok(path)
}

fn assert_pack(window: &mut VisualTestContext, name: &str) {
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        let nodes = accessibility_snapshots(w);
        let id = ElementId::from("modpack-import-install");
        let installs = nodes
            .iter()
            .filter(|n| n.role() == Some(Role::Button) && n.path().contains(&id))
            .count();
        assert_eq!(installs, 1, "only one pack may be reviewed");
        assert!(
            nodes
                .iter()
                .any(|n| n.value() == Some(name) || n.label() == Some(name)),
            "expected {name}"
        );
    });
}

enum FirstAction {
    Install,
    Cancel,
    Escape,
}

fn review_two(action: FirstAction) -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path().join("data"))?.with_isolated_accounts();
    let first = pack(root.path(), "First")?;
    let paths = [first.clone(), first, pack(root.path(), "Second")?];
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut window, view) = home_window(&app, crate::Startup::from_snapshot(snapshot))?;
    window.simulate_resize(size(px(1128.), px(840.)));
    drop_files(&mut window, paths);
    wait_for_review(&mut window);
    assert_pack(&mut window, "First");
    match action {
        FirstAction::Install => click_review(&mut window, "modpack-import-install"),
        FirstAction::Escape => {
            window.simulate_keystrokes("escape");
            window.run_until_parked();
        }
        FirstAction::Cancel => {
            drop_files(&mut window, [pack(root.path(), "Third")?]);
            assert!(window.debug_bounds("import-busy").is_some());
            assert_pack(&mut window, "First");
            click_review(&mut window, "modpack-import-cancel");
        }
    }
    assert_pack(&mut window, "Second");
    assert!(window.debug_bounds("import-busy").is_none());
    click_review(&mut window, "modpack-import-cancel");
    assert!(!window.update(|w, cx| w.has_active_dialog(cx)));
    app.read(|cx| {
        let attempts = view.read(cx).modpack_attempts.read(cx);
        let names: Vec<_> = attempts
            .iter()
            .map(|(_, attempt)| attempt.import_name.as_deref())
            .collect();
        assert_eq!(
            names,
            if matches!(action, FirstAction::Install) {
                vec![Some("First")]
            } else {
                vec![]
            }
        );
    });
    app.quit();
    Ok(())
}

#[test]
fn cancel_advances_without_appending_a_later_drop() -> gpui::Result<()> {
    review_two(FirstAction::Cancel)
}

#[test]
fn install_advances_without_submitting_the_next_pack() -> gpui::Result<()> {
    review_two(FirstAction::Install)
}

#[test]
fn escape_advances_without_submitting_either_pack() -> gpui::Result<()> {
    review_two(FirstAction::Escape)
}

#[test]
fn mixed_drop_reviews_the_original_packs_after_resource_confirmation() -> gpui::Result<()> {
    use crate::test_zip as zip;
    use axlauncher_state::profile::{self, Game};
    use axlauncher_storage::DataPath;

    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path().join("data"))?.with_isolated_accounts();
    profile::create(data.path(DataPath::Profiles), "Meadow", Game::new("1.21.1"))?;
    let jar = root.path().join("lantern.jar");
    let mut archive = zip::ZipWriter::new(std::fs::File::create(&jar)?);
    archive.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default())?;
    archive.write_all(br#"{"id":"lantern"}"#)?;
    archive.finish()?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut window, _view) = home_window(&app, crate::Startup::from_snapshot(snapshot))?;
    let paths = [
        pack(root.path(), "First")?,
        jar,
        pack(root.path(), "Second")?,
    ];
    drop_files(&mut window, paths);
    wait_for_review(&mut window);
    drop_files(&mut window, [root.path().to_owned()]);
    assert!(window.debug_bounds("import-busy").is_some());
    click_review(&mut window, "drop-import");
    for name in ["First", "Second"] {
        assert_pack(&mut window, name);
        assert!(window.debug_bounds("import-busy").is_none());
        click_review(&mut window, "modpack-import-cancel");
    }
    assert!(!window.update(|w, cx| w.has_active_dialog(cx)));
    app.quit();
    Ok(())
}

#[test]
fn only_submitted_packs_reserve_names_across_dialogs() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path().join("data"))?.with_isolated_accounts();
    let first = pack(root.path(), "Meadow")?;
    let second = root.path().join("second.mrpack");
    let third = root.path().join("third.mrpack");
    std::fs::copy(&first, &second)?;
    std::fs::copy(&first, &third)?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let app = TestAppContext::single();
    let (mut window, _view) = home_window(&app, crate::Startup::from_snapshot(snapshot))?;
    drop_files(&mut window, [first, second, third]);
    wait_for_review(&mut window);
    for (name, action) in [
        ("Meadow", "modpack-import-cancel"),
        ("Meadow", "modpack-import-install"),
        ("Meadow (2)", "modpack-import-cancel"),
    ] {
        window.update(|w, cx| {
            w.draw(cx).clear(cx);
            assert!(
                accessibility_snapshots(w)
                    .iter()
                    .any(|n| n.value() == Some(name)),
                "expected folder {name}"
            );
        });
        click_review(&mut window, action);
    }
    assert!(!window.update(|w, cx| w.has_active_dialog(cx)));
    app.quit();
    Ok(())
}

pub(super) fn drop_files(window: &mut VisualTestContext, paths: impl IntoIterator<Item = PathBuf>) {
    let position = point(px(150.), px(200.));
    send_drop(
        window,
        FileDropEvent::Entered {
            position,
            paths: ExternalPaths(paths.into_iter().collect()),
        },
    );
    send_drop(window, FileDropEvent::Submit { position });
}
