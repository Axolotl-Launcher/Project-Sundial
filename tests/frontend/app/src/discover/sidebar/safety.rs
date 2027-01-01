// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::{events::DesktopLifecycle, settings::LauncherLanguage};
use axlauncher_ui::{Palette, WindowOptions, accessibility_snapshots, kit, px, size};
use gpui::{TestAppContext, VisualTestContext};

#[test]
fn warnings_are_prominent_and_check_dates_are_relative_to_now() {
    for status in [
        Status::Malware,
        Status::OtherPlatform,
        Status::Unconfirmed,
        Status::Warning,
    ] {
        assert!(elevated(status));
    }
    assert!(!elevated(Status::NotChecked));
    assert!(!elevated(Status::Passed));
    let app = TestAppContext::single();
    app.update(|cx| {
        crate::i18n::set_language(LauncherLanguage::SimplifiedChinese, cx);
        assert_eq!(
            checked_at("2026-01-01T00:00:00Z", 1768176000, cx).as_deref(),
            Some("上次检查于 11 天前")
        );
        assert!(checked_at("invalid", 100, cx).is_none());
    });
    app.quit();
}

fn report_lines(window: &Window) -> Vec<gpui::Bounds<gpui::Pixels>> {
    let mut lines: Vec<_> = Vec::new();
    for quad in window.painted_quads() {
        let bounds = quad.bounds.map(|p| px(p.as_f32() / window.scale_factor()));
        if bounds.size.height == px(12.) && bounds.size.width > px(32.) && !lines.contains(&bounds)
        {
            lines.push(bounds);
        }
    }
    lines
}

#[test]
fn pending_report_reserves_four_rows_and_yields_to_retry_on_failure() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let lifecycle = DesktopLifecycle::start()?;
    let __events_46 = lifecycle.events();
    let (handle, card) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, move |_, cx| {
            cx.new(|_| Safety {
                key: Key::modrinth("project").unwrap(),
                runtime: __events_46.runtime(),
                result: None,
                request: None,
            })
        })
    })?;
    let mut test = VisualTestContext::from_window(handle, &app);
    for width in [304., 480.] {
        test.simulate_resize(size(px(width), px(400.)));
        test.update(|window, cx| {
            window.draw(cx).clear(cx);
            let lines = report_lines(window);
            assert_eq!(lines.len(), 4);
            assert!(lines.iter().all(|line| line.right() < px(width)));
        });
    }
    card.update(&mut test, |card, cx| {
        card.result = Some(Err(Error::Unavailable));
        cx.notify();
    });
    test.update(|window, cx| {
        window.draw(cx).clear(cx);
        assert!(report_lines(window).is_empty());
        assert!(
            accessibility_snapshots(window)
                .iter()
                .any(|node| node.label() == Some(tr(cx, "discover.retry")))
        );
    });
    app.quit();
    Ok(())
}
