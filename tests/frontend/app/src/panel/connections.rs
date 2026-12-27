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
    let __events_41 = lifecycle.events();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            create(Some(service), __events_41, window, cx)
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.simulate_resize(size(px(720.), px(560.)));
    settle(&mut window, &view);
    check(&mut window, &view);
    // Escape detaches the cancellation request. Drain its desktop wakeups before GPUI blocks on quit.
    drop(lifecycle);
    window.run_until_parked();
    if let Some(bytes) = document {
        assert_eq!(std::fs::read(path)?, bytes);
    } else {
        assert!(!path.exists());
    }
    app.quit();
    Ok(())
}

#[test]
fn cancelling_room_sign_in_does_not_request_any_nodes() -> gpui::Result<()> {
    with_connections(None, |window, view| {
        let mut login = view.update_in(window, |view, w, cx| view.login_for_room(w, cx));
        settle(window, view);
        assert!(view.read_with(window, |view, _| matches!(view.step, Some(Step::Key(_)))));
        window.simulate_keystrokes("escape");
        settle(window, view);
        assert!(login.try_recv().is_err());
        assert!(view.read_with(window, |view, _| view.sakura_id().is_none()));
    })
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

#[cfg(debug_assertions)]
fn begin_shimu(window: &mut VisualTestContext, view: &Entity<Connections>) -> url::Url {
    view.update_in(window, |view, w, cx| {
        view.request(Command::Begin(Provider::Shimu), w, cx)
    });
    let deadline = Instant::now() + Duration::from_secs(8);
    while !view.read_with(window, |v, _| matches!(v.step, Some(Step::Browser { .. }))) {
        window.run_until_parked();
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    let url = url::Url::parse(&window.opened_url().unwrap()).unwrap();
    assert_eq!(url.origin().ascii_serialization(), "https://www.mcimg.com");
    assert_eq!(url.path(), "/oauth/authorize");
    check_callback(window, view, false);
    url
}

#[cfg(debug_assertions)]
fn check_callback(window: &mut VisualTestContext, view: &Entity<Connections>, expanded: bool) {
    window.run_until_parked();
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        let input = view.read(cx).input.read(cx);
        assert_eq!(input.focus_handle(cx).is_focused(w), expanded);
        let controls = axlauncher_ui::accessibility_snapshots(w);
        for id in ["shimu-callback", "connection-continue"] {
            let id = gpui::ElementId::from(id);
            assert_eq!(
                controls.iter().any(|node| node.path().contains(&id)),
                expanded,
                "{id:?}"
            );
        }
    });
}

#[test]
#[cfg(debug_assertions)]
fn automatic_callback_reaches_the_collapsed_browser_prompt() -> gpui::Result<()> {
    use axlauncher_core::desktop::accounts::external::forward_callback;

    with_connections(None, |window, view| {
        let url = begin_shimu(window, view);
        let state = url.query_pairs().find(|(key, _)| key == "state").unwrap().1;
        let denied = format!("axolotl://oauth/callback?state={state}&error=access_denied");
        assert!(forward_callback(&denied));
        settle(window, view);
        window.update(|w, cx| {
            let panel = view.read(cx);
            assert_eq!(panel.message, Some("connections.denied"));
            assert!(panel.room_notice().is_none());
            assert!(panel.step.is_none());
            assert!(panel.shimu_trigger.is_focused(w));
        });
    })
}

#[test]
#[cfg(debug_assertions)]
fn browser_prompt_accepts_only_this_attempt_and_escape_returns_to_shimu() -> gpui::Result<()> {
    use axlauncher_core::desktop::settings::LauncherLanguage;

    with_connections(None, |window, view| {
        window.simulate_resize(size(px(640.), px(560.)));
        begin_shimu(window, view);
        let toggle = window.debug_bounds("connections.no-redirect").unwrap();
        window.simulate_click(toggle.center(), gpui::Modifiers::default());
        for (width, language) in [
            (1128., LauncherLanguage::SimplifiedChinese),
            (640., LauncherLanguage::TraditionalChinese),
            (640., LauncherLanguage::English),
        ] {
            window.simulate_resize(size(px(width), px(560.)));
            window.update(|_, cx| crate::i18n::set_language(language, cx));
            check_callback(window, view, true);
            let form = window.debug_bounds("connections.use-link").unwrap();
            assert!(form.left() >= px(0.) && form.right() <= px(width));
            assert!(form.top() >= px(0.) && form.bottom() <= px(560.));
        }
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
        let toggle = window.debug_bounds("connections.no-redirect").unwrap();
        window.simulate_click(toggle.center(), gpui::Modifiers::default());
        check_callback(window, view, false);
        let keystroke = window.update(|_, cx| {
            gpui::Keystroke::parse_with_os("space", cx.platform_info().os).unwrap()
        });
        window.simulate_event(gpui::KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        window.simulate_event(gpui::KeyUpEvent { keystroke });
        check_callback(window, view, true);
        window.simulate_keystrokes("escape");
        settle(window, view);
        window.update(|w, cx| {
            let v = view.read(cx);
            assert!(v.step.is_none());
            assert!(v.shimu_trigger.is_focused(w));
            assert!(v.message.is_none());
        });
        begin_shimu(window, view);
        window.simulate_keystrokes("escape");
        settle(window, view);
    })
}
