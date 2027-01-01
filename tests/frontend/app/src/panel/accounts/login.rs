// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::{
    accounts::AccountId, bootstrap::DataRoot, events::DesktopLifecycle,
};
use axlauncher_storage::DataDir;
use axlauncher_ui::{AppContext, Palette, WindowOptions, kit};
use gpui::TestAppContext;
use std::time::{Duration, Instant};

#[test]
fn switching_to_device_code_ignores_late_browser_events_and_keeps_the_target() -> gpui::Result<()> {
    let directory = tempfile::tempdir()?;
    let data = DataRoot::from(DataDir::isolated(directory.path())?.with_isolated_accounts());
    let lifecycle = DesktopLifecycle::start()?;
    let app = TestAppContext::single();
    let __events_19 = lifecycle.events();
    let (_, panel) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            cx.new(|cx| AccountsPanel::new(Some(&data), None, __events_19, window, cx))
        })
    })?;
    let deadline = Instant::now() + Duration::from_secs(8);
    while app.read(|cx| panel.read(cx).working) {
        assert!(Instant::now() < deadline);
        app.run_until_parked();
        std::thread::yield_now();
    }
    let id = AccountId::Microsoft("aeeee337-fa3b-48d1-b201-4866a1260456".parse()?);
    let expected = Some(AccountKey::new(id.uuid(), id));
    app.update(|cx| {
        panel.update(cx, |view, cx| {
            let service = view.desktop().unwrap();
            view.login = Some(Attempt {
                stage: Stage::Starting,
                cancellation: SignInCancellation::default(),
                method: Method::Browser,
                expected,
                restart: None,
            });
            view.switch_method(Method::Device, cx);
            view.show_sign_in(
                &service,
                Stage::Browser {
                    url: "https://example.test/".into(),
                },
                cx,
            );
            assert!(matches!(
                view.login.as_ref().unwrap().stage,
                Stage::Starting
            ));
            view.finish_sign_in(&service, Err("Browser callback failed".into()), cx);
            let attempt = view.login.as_ref().unwrap();
            assert!(attempt.method == Method::Device);
            assert_eq!(attempt.expected, expected);
            assert!(view.error.is_none());
            view.cancel_sign_in(cx);
        })
    });
    assert!(app.opened_url().is_none());
    app.quit();
    Ok(())
}
