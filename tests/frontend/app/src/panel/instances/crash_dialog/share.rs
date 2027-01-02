// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{Context, IntoElement, Render, WindowOptions, kit};
use gpui::{TestAppContext, VisualTestContext};

pub(super) struct Content;

impl Render for Content {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        v_flex()
    }
}

#[test]
fn completing_a_dismissed_upload_does_not_close_the_active_dialog() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Content))
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|window, cx| {
        let deletion = Rc::new(Cell::new(Deletion::Pending));
        let request = Rc::downgrade(&deletion);
        drop(deletion);
        open_quiet_dialog(window, cx, |dialog, _, _| dialog.title("Another dialog"));
        finish_deletion(&request, Ok(()), window, cx);
        assert!(window.has_active_dialog(cx));
    });
    app.quit();
    Ok(())
}

#[test]
fn insights_update_the_original_dialog_and_release_it_on_dismissal() -> gpui::Result<()> {
    use axlauncher_ui::{Palette, accessibility_snapshots};

    let app = TestAppContext::single();
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Light.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Content))
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    let owner = window.update(|w, cx| {
        let result = Rc::new(OnceCell::new());
        let owner = Rc::downgrade(&result);
        show_insights("console.log".into(), result, w, cx);
        w.draw(cx).clear(cx);
        assert!(
            accessibility_snapshots(w)
                .iter()
                .any(|n| n.value() == Some(tr(cx, "log-share.analyzing")))
        );
        owner
            .upgrade()
            .unwrap()
            .set(Ok("Analysis result".into()))
            .unwrap();
        w.refresh();
        w.draw(cx).clear(cx);
        assert!(
            accessibility_snapshots(w)
                .iter()
                .any(|n| n.value() == Some("Analysis result"))
        );
        owner
    });
    window.simulate_keystrokes("escape");
    window.run_until_parked();
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        assert!(!w.has_active_dialog(cx));
        assert!(owner.upgrade().is_none());
    });
    app.quit();
    Ok(())
}

#[test]
fn sharing_errors_use_the_active_locale_and_keep_server_payloads_out_of_alerts() {
    use axlauncher_core::desktop::settings::LauncherLanguage;
    let app = TestAppContext::single();
    app.update(|cx| {
        for language in [
            LauncherLanguage::English,
            LauncherLanguage::SimplifiedChinese,
        ] {
            crate::i18n::set_language(language, cx);
            let wait = failure_message(
                LogShareError::RateLimited {
                    retry_after: Some(17),
                }
                .into(),
                cx,
            );
            assert!(wait.contains("17"));
            assert!(!wait.contains("Some("));
            let missing =
                failure_message(LogShareError::RateLimited { retry_after: None }.into(), cx);
            assert_eq!(missing, tr(cx, "log-share.rate-limited"));
            let response = failure_message(
                LogShareError::Rejected {
                    code: 422,
                    message: "raw server payload".into(),
                }
                .into(),
                cx,
            );
            assert!(response.contains("422"));
            assert!(!response.contains("raw server payload"));
            assert!(failure_message(Failure::McLogsLimit, cx).contains("mclo.gs"));
        }
    });
    app.quit();
}

#[test]
fn a_share_code_requires_a_link_that_fits_a_single_symbol() {
    let image = qr::render("https://mclo.gs/Example").unwrap();
    assert_eq!(image.frame_count(), 1);
    let size = image.size(0);
    assert_eq!(size.width, size.height);
    assert!(qr::render(&"a".repeat(4000)).is_none());
}
