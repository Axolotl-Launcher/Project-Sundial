// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::{accounts::for_root, events::DesktopLifecycle};
use axlauncher_storage::DataDir;
use axlauncher_ui::{Palette, WindowOptions, kit, size};
use gpui::{TestAppContext, VisualTestContext};
use std::time::{Duration, Instant};

fn settle(window: &mut VisualTestContext, view: &Entity<Connections>) {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        window.run_until_parked();
        window.update(|window, cx| window.draw(cx).clear(cx));
        if view.read_with(window, |view, _| view.loaded && view.pending.is_none()) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the account request did not complete"
        );
        std::thread::yield_now();
    }
}

#[test]
fn a_masked_key_dialog_rejects_bad_headers_and_escape_returns_to_the_row() -> gpui::Result<()> {
    let dir = tempfile::tempdir()?;
    let lifecycle = DesktopLifecycle::start()?;
    let data = DataDir::isolated(dir.path())?.with_isolated_accounts();
    let service = for_root(data, &lifecycle.events());
    let app = TestAppContext::single();
    let (handle, view) = app.update(|cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| Connections::new(Some(service), window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(720.), px(560.)));
    settle(&mut window, &view);
    view.update_in(&mut window, |view, w, cx| {
        view.request(Command::Begin(Provider::SakuraFrp), w, cx)
    });
    settle(&mut window, &view);
    assert!(view.read_with(&window, |view, _| matches!(view.step, Some(Step::Key(_)))));
    window.simulate_keystrokes("enter");
    settle(&mut window, &view);
    view.read_with(&window, |view, cx| {
        assert_eq!(view.message, Some("connections.invalid"));
        assert!(view.input.read(cx).value().is_empty());
    });
    window.simulate_keystrokes("escape");
    settle(&mut window, &view);
    window.update(|w, cx| {
        let panel = view.read(cx);
        assert!(panel.step.is_none());
        assert!(panel.trigger.is_focused(w));
        assert_eq!(panel.rows[0].status, Status::Disconnected);
    });
    assert!(!dir.path().join("settings/accounts.json").exists());
    app.quit();
    Ok(())
}
