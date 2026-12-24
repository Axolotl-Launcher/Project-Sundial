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
        if view.read_with(window, |view, _| view.pending.is_none()) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the account request did not complete"
        );
        std::thread::yield_now();
    }
}

fn with_connections(
    document: Option<&[u8]>,
    check: impl FnOnce(&mut VisualTestContext, &Entity<Connections>),
) -> gpui::Result<()> {
    let dir = tempfile::tempdir()?;
    let lifecycle = DesktopLifecycle::start()?;
    let data = DataDir::isolated(dir.path())?.with_isolated_accounts();
    let path = axlauncher_storage::AccountPaths::for_data(&data)?.document();
    if let Some(bytes) = document {
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(&path, bytes)?;
    }
    let service = for_root(data, &lifecycle.events());
    let app = TestAppContext::single();
    let (handle, view) = app.update(|cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            create(Some(service), lifecycle.events(), window, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(720.), px(560.)));
    settle(&mut window, &view);
    check(&mut window, &view);
    if let Some(bytes) = document {
        assert_eq!(std::fs::read(path)?, bytes);
    } else {
        assert!(!path.exists());
    }
    app.quit();
    Ok(())
}

#[test]
fn a_service_error_stops_loading_and_shows_the_storage_failure() -> gpui::Result<()> {
    with_connections(Some(br#"{"schema_version":99}"#), |window, view| {
        view.read_with(window, |view, _| {
            assert_eq!(view.message, Some("connections.storage"));
            assert!(view.pending.is_none());
        });
    })
}

fn begin(window: &mut VisualTestContext, view: &Entity<Connections>) -> AttemptId {
    view.update_in(window, |view, w, cx| {
        view.request(Command::Begin(Provider::SakuraFrp), w, cx)
    });
    settle(window, view);
    view.read_with(window, |view, _| match view.step {
        Some(Step::Key(id)) => id,
        _ => panic!("missing key prompt"),
    })
}

#[test]
#[cfg(debug_assertions)]
fn the_open_dialog_tracks_verification_and_requires_explicit_consent() -> gpui::Result<()> {
    with_connections(None, |window, view| {
        let attempt = begin(window, view);
        assert!(window.debug_bounds("connections.verify").is_some());
        view.update_in(window, |view, w, cx| {
            view.finish(
                Outcome::Review {
                    attempt,
                    name: "Verified".into(),
                    replacing: true,
                    restricted: true,
                },
                w,
                cx,
            );
        });
        settle(window, view);
        assert!(window.debug_bounds("connections.verify").is_none());
        assert!(window.debug_bounds("connections.confirm").is_some());
        window.simulate_keystrokes("enter");
        settle(window, view);
        assert!(view.read_with(window, |view, _| matches!(
            view.step,
            Some(Step::Review { .. })
        )));
        view.update_in(window, |view, w, cx| {
            view.finish(Outcome::OfferTemporary(attempt), w, cx)
        });
        settle(window, view);
        assert!(window.debug_bounds("connections.once").is_some());
        window.simulate_keystrokes("escape");
        settle(window, view);
    })
}

#[test]
fn a_masked_key_dialog_rejects_bad_headers_and_escape_returns_to_the_row() -> gpui::Result<()> {
    with_connections(None, |window, view| {
        begin(window, view);
        window.simulate_keystrokes("enter");
        settle(window, view);
        view.read_with(window, |view, cx| {
            assert_eq!(view.message, Some("connections.invalid"));
            assert!(view.input.read(cx).value().is_empty());
        });
        window.simulate_keystrokes("escape");
        settle(window, view);
        window.update(|w, cx| {
            let panel = view.read(cx);
            assert!(panel.step.is_none());
            assert!(panel.trigger.is_focused(w));
            assert_eq!(panel.rows[0].status, Status::Disconnected);
        });
    })
}
