// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::content_catalog::CatalogDownloadError;
use axlauncher_core::desktop::events::DesktopLifecycle;
use axlauncher_ui::{AppContext, Palette, WindowOptions, kit, open_quiet_dialog};
use gpui::{ParentElement, TestAppContext, VisualTestContext};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[test]
fn cancelling_the_chooser_keeps_the_active_lookup_and_restores_saving() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start()?;
    let scratch = tempfile::tempdir()?;
    let data = axlauncher_storage::DataDir::isolated(scratch.path())?;
    let __events_20 = lifecycle.events();
    let (handle, body) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        kit::open_window(WindowOptions::default(), cx, move |_, cx| {
            super::super::tests::dialog(__events_20, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    let mut pending = body.update_in(&mut window, |view, window, cx| {
        view.paths = Some(data.into());
        let key = ("release".into(), "1.21.1".into(), None);
        let (_, pending) = view.begin_dependencies(key, true).unwrap();
        assert!(view.can_save());
        view.save_all(true, window, cx);
        view.save_all(false, window, cx);
        view.save_single_release(window, cx);
        assert!(!view.busy());
        let prompt = cx.prompt_for_new_path(scratch.path(), Some("mod.jar"));
        view.choose(window, cx, async move { chosen(prompt.await) }, |_| {
            panic!("a cancelled chooser submitted a download")
        });
        assert!(!view.can_save());
        pending
    });
    assert!(app.did_prompt_for_new_path());
    app.simulate_new_path_selection(|_| None);
    app.run_until_parked();
    app.read(|cx| assert!(body.read(cx).can_save()));
    assert_eq!(pending.try_recv(), Ok(None));
    app.quit();
    Ok(())
}

#[test]
fn a_confirmed_transfer_outlives_the_dialog_that_started_it() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start()?;
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| kit::Empty))
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    let ran = Arc::new(AtomicBool::new(false));
    let transfer = ran.clone();
    let body = window.update(|window, cx| {
        let body = super::super::tests::dialog(lifecycle.events(), cx);
        let content = body.clone();
        open_quiet_dialog(window, cx, move |dialog, _, _| {
            dialog.child(content.clone())
        });
        body
    });
    body.update_in(&mut window, |view, window, cx| {
        assert!(window.has_active_dialog(cx));
        let key = ("release".into(), "1.21.1".into(), None);
        let (_, mut pending) = view.begin_dependencies(key, true).unwrap();
        view.choosing = true;
        view.accept_choice(
            Ok(Some(())),
            move |()| {
                transfer.store(true, Ordering::SeqCst);
                Err(CatalogDownloadError::Cancelled)
            },
            window,
            cx,
        );
        assert!(pending.try_recv().is_err());
        assert!(!window.has_active_dialog(cx));
        assert!(!ran.load(Ordering::SeqCst));
    });
    drop(body);
    app.run_until_parked();
    assert!(ran.load(Ordering::SeqCst));
    app.quit();
    Ok(())
}
