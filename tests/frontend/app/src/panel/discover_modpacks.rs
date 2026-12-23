// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::settings::LauncherLanguage;
use axlauncher_ui::{AppContext, Palette, WindowExt, WindowOptions, accessibility_snapshots, kit};
use gpui::{TestAppContext, VisualTestContext};

use super::*;
use crate::i18n::set_language;

#[test]
fn installed_packs_show_one_toast_with_an_action_and_data_pack_guidance() -> gpui::Result<()> {
    let cx = TestAppContext::single();
    for language in [
        LauncherLanguage::English,
        LauncherLanguage::SimplifiedChinese,
    ] {
        cx.update(|cx| {
            set_language(language, cx);
            let plain = installed(false, cx);
            let notice = tr(cx, "modpacks.datapacks");
            assert!(plain.contains("Fixture"));
            assert!(!plain.contains(notice));
            assert_eq!(installed(true, cx), format!("{plain}\n{notice}"));
        });
    }
    check_install_toast(cx)
}

fn check_install_toast(app: TestAppContext) -> gpui::Result<()> {
    let root = crate::test_tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(root.path())?;
    let (snapshot, _lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let (handle, view) = app.update(|cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| RootView::new(crate::Startup::from_snapshot(snapshot), window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    let attempts = app.read(|cx| view.read(cx).modpack_attempts.clone());
    attempts.update(&mut window, |attempts, cx| {
        attempts.finish_test_import("Fixture", fixture_id(), cx);
    });
    window.run_until_parked();
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        assert_eq!(w.notifications(cx).len(), 1);
        assert!(accessibility_snapshots(w).iter().any(|node| {
            node.visible() && node.label() == Some(tr(cx, "modpack-toast.open-instance"))
        }));
        assert!(attempts.read(cx).iter().next().is_none());
    });
    // Close panel subscriptions before the desktop lifecycle drains the event bus.
    app.quit();
    Ok(())
}

fn fixture_id() -> InstanceId {
    InstanceId::from_profile("a36b338e-730e-41a7-9362-ecf7e5268de5").unwrap()
}

fn installed(root_data_packs: bool, cx: &App) -> String {
    let outcome = ModpackTerminalOutcome::Installed {
        instance: fixture_id(),
        root_data_packs,
    };
    let (tone, message) = attempt_notice(&outcome, "Fixture", "", cx).unwrap();
    assert!(matches!(tone, NotificationType::Success));
    message
}
