// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::content_catalog::CatalogDownloadError;
use axlauncher_ui::{AppContext, Palette, WindowOptions, kit, open_quiet_dialog};
use gpui::{TestAppContext, VisualTestContext};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[test]
fn a_confirmed_transfer_outlives_the_dialog_that_started_it() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (handle, _) = app.update(|cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| kit::Empty))
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    let ran = Arc::new(AtomicBool::new(false));
    let transfer = ran.clone();
    window.update(|window, cx| {
        open_quiet_dialog(window, cx, |dialog, _, _| dialog.title("Download"));
        assert!(window.has_active_dialog(cx));
        start_download(
            move || {
                transfer.store(true, Ordering::SeqCst);
                Err(CatalogDownloadError::Cancelled)
            },
            window,
            cx,
        );
        assert!(!window.has_active_dialog(cx));
        assert!(!ran.load(Ordering::SeqCst));
    });
    app.run_until_parked();
    assert!(ran.load(Ordering::SeqCst));
    app.quit();
    Ok(())
}
