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
fn the_key_guide_keeps_steps_in_order_and_opens_the_sakura_dashboard() -> gpui::Result<()> {
    use axlauncher_core::desktop::settings::LauncherLanguage;

    with_connections(None, |window, view| {
        begin(window, view);
        for (width, language) in [
            (1128., LauncherLanguage::SimplifiedChinese),
            (640., LauncherLanguage::TraditionalChinese),
            (640., LauncherLanguage::English),
        ] {
            window.simulate_resize(size(px(width), px(560.)));
            window.update(|_, cx| crate::i18n::set_language(language, cx));
            settle(window, view);
            let [open, copy, paste] =
                ["connections.panel", "connections.copy", "connections.paste"]
                    .map(|id| window.debug_bounds(id).unwrap());
            assert_eq!(open.left(), copy.left());
            assert_eq!(copy.left(), paste.left());
            assert!(open.bottom() <= copy.top() && copy.bottom() <= paste.top());
            let form = window.debug_bounds("connections.verify").unwrap();
            assert!(form.left() >= px(0.) && form.right() <= px(width));
            assert!(form.top() >= px(0.) && form.bottom() <= px(560.));
        }
        window.update(|w, cx| {
            assert!(view.read(cx).input.read(cx).focus_handle(cx).is_focused(w));
        });
        let link = window.debug_bounds("sakura-panel").unwrap();
        window.simulate_click(link.center(), gpui::Modifiers::default());
        assert_eq!(
            window.opened_url().as_deref(),
            Some("https://www.natfrp.com/user/")
        );
        window.simulate_keystrokes("escape");
        settle(window, view);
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
        assert!(window.debug_bounds("connections.panel").is_none());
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

#[test]
#[cfg(debug_assertions)]
fn browser_prompt_accepts_only_this_attempt_and_escape_returns_to_shimu() -> gpui::Result<()> {
    with_connections(None, |window, view| {
        window.simulate_resize(size(px(640.), px(560.)));
        view.update_in(window, |view, w, cx| {
            view.request(Command::Begin(Provider::Shimu), w, cx)
        });
        let deadline = Instant::now() + Duration::from_secs(8);
        while !view.read_with(window, |v, _| matches!(v.step, Some(Step::Browser(_)))) {
            window.run_until_parked();
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        window.run_until_parked();
        window.update(|w, cx| w.draw(cx).clear(cx));
        assert!(
            window
                .opened_url()
                .unwrap()
                .starts_with("https://www.mcimg.com/oauth/authorize?")
        );
        let form = window.debug_bounds("connections.use-link").unwrap();
        assert!(form.left() >= px(0.) && form.right() <= px(640.));
        assert!(form.top() >= px(0.) && form.bottom() <= px(560.));
        let input = view.read_with(window, |view, _| view.input.clone());
        input.update_in(window, |input, w, cx| {
            input.set_value("axolotl://oauth/callback?state=stale&code=fake", w, cx)
        });
        window.simulate_keystrokes("enter");
        window.run_until_parked();
        view.read_with(window, |v, cx| {
            assert_eq!(v.message, Some("connections.invalid-link"));
            assert!(v.input.read(cx).value().is_empty());
        });
        window.simulate_keystrokes("escape");
        settle(window, view);
        window.update(|w, cx| {
            let v = view.read(cx);
            assert!(v.step.is_none());
            assert!(v.shimu_trigger.is_focused(w));
            assert!(v.message.is_none());
        });
    })
}
