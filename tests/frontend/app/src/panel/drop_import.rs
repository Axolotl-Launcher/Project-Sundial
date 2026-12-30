// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::io::Write;
use std::time::{Duration, Instant};

use axlauncher_core::desktop::settings::LauncherLanguage;
use axlauncher_state::profile::{self, Game};
use axlauncher_storage::{DataDir, DataPath};
use axlauncher_ui::{ExternalPaths, Palette, px, size};
use gpui::{TestAppContext, VisualTestContext};

use crate::panel::home::home_window;

fn wait_for_review(window: &mut VisualTestContext) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        window.run_until_parked();
        window.update(|w, cx| w.draw(cx).clear(cx));
        if window.debug_bounds("drop-import").is_some() {
            return;
        }
        assert!(Instant::now() < deadline, "drop review did not open");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn check_actions(window: &mut VisualTestContext, width: f32) {
    window.simulate_resize(size(px(width), px(640.)));
    window.run_until_parked();
    window.update(|w, cx| w.draw(cx).clear(cx));
    let cancel = window.debug_bounds("drop-cancel").unwrap();
    let import = window.debug_bounds("drop-import").unwrap();
    assert!(cancel.left() >= px(0.) && cancel.right() <= import.left());
    assert!(import.right() <= px(width));
    for bounds in [cancel, import] {
        assert!(bounds.top() >= px(0.) && bounds.bottom() <= px(640.));
        assert!(bounds.size.width > px(0.) && bounds.size.height > px(0.));
    }
}

#[test]
fn drop_review_keeps_both_actions_visible_when_resized() -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    profile::create(data.path(DataPath::Profiles), "Meadow", Game::new("1.21.1"))?;
    let source = root.path().join("lantern.jar");
    let mut archive = zip::ZipWriter::new(std::fs::File::create(&source)?);
    archive.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default())?;
    archive.write_all(br#"{"id":"lantern"}"#)?;
    archive.finish()?;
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
        check_actions(&mut window, 640.);
        check_actions(&mut window, 1128.);
    }
    app.quit();
    Ok(())
}
