// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::settings::LauncherLanguage;
use axlauncher_ui::{
    AppContext, Context, Palette, Render, WindowOptions, accessibility_snapshots, kit, px, size,
};
use gpui::{Modifiers, TestAppContext, VisualTestContext};

#[test]
fn samples_resolve_real_rules_and_log_locations() {
    for &(sample, key) in QUICK.iter().chain(MORE) {
        let (report, _) = sample.report().unwrap();
        let analysis = report.analysis();
        assert!(report.console_log().as_os_str().is_empty());
        match sample {
            CrashSample::Multiple => {
                assert_eq!(analysis.primary.as_ref().unwrap().id, "fabric-dependencies");
                assert_eq!(analysis.secondary.len(), 1);
                assert_eq!(analysis.secondary[0].id, "incompatible-mods");
            }
            CrashSample::Possible => {
                assert!(analysis.primary.is_none());
                assert_eq!(analysis.secondary[0].id, "out-of-memory");
            }
            CrashSample::Unknown | CrashSample::Silent => {
                assert!(analysis.primary.is_none());
                assert!(analysis.secondary.is_empty());
                assert_eq!(
                    report.log_names().next().is_none(),
                    matches!(sample, CrashSample::Silent)
                );
            }
            _ => {
                let finding = analysis
                    .primary
                    .as_ref()
                    .unwrap_or_else(|| panic!("{sample:?}"));
                assert_eq!(finding.title_key, key);
                assert!(analysis.secondary.is_empty());
            }
        }
        for finding in analysis.primary.iter().chain(&analysis.secondary) {
            let at =
                axlauncher_core::desktop::diagnostics::LogLocation::for_finding(finding).unwrap();
            let log = report.log_preview(at.name).unwrap();
            let line = log.text().lines().nth(at.line - 1).unwrap();
            assert!(
                line.contains(&report.evidence_excerpt(finding).unwrap()),
                "{sample:?}"
            );
        }
    }
}

struct Samples;

impl Render for Samples {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        controls(cx)
    }
}

fn click(visual: &mut VisualTestContext, key: &'static str) {
    visual.run_until_parked();
    let point = visual.update(|window, cx| {
        window.draw(cx).clear(cx);
        accessibility_snapshots(window)
            .iter()
            .find(|node| node.visible() && node.label() == Some(tr(cx, key)))
            .unwrap_or_else(|| panic!("missing {key}"))
            .bounds()
            .center()
    });
    visual.simulate_click(point, Modifiers::default());
    visual.run_until_parked();
}

#[test]
fn previews_open_from_shortcuts_and_menu_without_live_actions() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Samples))
    })?;
    let mut visual = VisualTestContext::from_window(handle, &app);
    visual.simulate_accessibility_activation();
    visual.simulate_resize(size(px(1128.), px(720.)));
    click(&mut visual, "crash.rule.incompatible-mods.title");
    check_dialog(
        &mut visual,
        "crash.start-title",
        "crash.rule.incompatible-mods.title",
        "crash.mods",
    );
    click(&mut visual, "crash.preview-multiple");
    click(&mut visual, "crash.copy-summary");
    visual.update(|_, cx| {
        let summary = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap();
        assert!(summary.contains("Fabric dependencies need attention"));
        assert!(summary.contains("Possible cause · Mods are incompatible"));
        assert!(!summary.contains(tr(cx, "crash.unrecognized")));
    });
    check_dialog(
        &mut visual,
        "crash.start-title",
        "crash.rule.fabric-dependencies.title",
        "crash.mods",
    );
    click(&mut visual, "crash.preview-more");
    click(&mut visual, "crash.rule.out-of-memory.title");
    check_dialog(
        &mut visual,
        "crash.game-title",
        "crash.rule.out-of-memory.title",
        "crash.memory",
    );
    app.quit();
    Ok(())
}

#[test]
fn compact_chinese_previews_can_be_opened_and_closed_in_sequence() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Light.install(cx);
        crate::i18n::set_language(LauncherLanguage::SimplifiedChinese, cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Samples))
    })?;
    let mut visual = VisualTestContext::from_window(handle, &app);
    visual.simulate_accessibility_activation();
    visual.simulate_resize(size(px(640.), px(620.)));
    for &(sample, key) in QUICK.iter().chain(MORE) {
        visual.update(|window, cx| open(sample, window, cx));
        visual.run_until_parked();
        visual.update(|window, cx| {
            window.draw(cx).clear(cx);
            assert!(window.has_active_dialog(cx));
            let expected = match sample {
                CrashSample::Multiple => "共 2 个可能原因",
                CrashSample::Possible => "可能原因 · 内存不足",
                _ => tr(cx, key),
            };
            let nodes = accessibility_snapshots(window);
            assert!(
                nodes
                    .iter()
                    .any(|node| node.visible() && node.value() == Some(expected)),
                "{sample:?}"
            );
            assert!(
                !nodes
                    .iter()
                    .any(|node| node.label() == Some(tr(cx, "log-share.mclogs")))
            );
        });
        visual.simulate_keystrokes("escape");
        visual.run_until_parked();
        visual.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    }
    app.quit();
    Ok(())
}

fn check_dialog(
    visual: &mut VisualTestContext,
    title: &'static str,
    finding: &'static str,
    action: &'static str,
) {
    visual.update(|window, cx| {
        window.draw(cx).clear(cx);
        assert!(window.has_active_dialog(cx));
        let nodes = accessibility_snapshots(window);
        for key in [title, finding] {
            assert!(
                nodes
                    .iter()
                    .any(|node| node.visible() && node.value() == Some(tr(cx, key))),
                "{key}"
            );
        }
        for key in ["crash.retry", action] {
            let button = nodes
                .iter()
                .find(|node| node.label() == Some(tr(cx, key)))
                .unwrap();
            assert_eq!(button.disabled(), Some(true));
        }
        for key in ["log-share.mclogs", "crash.upload", "crash.open-log"] {
            assert!(!nodes.iter().any(|node| node.label() == Some(tr(cx, key))));
        }
        if finding == "crash.rule.fabric-dependencies.title" {
            let possible = super::super::possible_cause("crash.rule.incompatible-mods.title", cx);
            assert!(
                nodes
                    .iter()
                    .any(|node| node.value() == Some(possible.as_str()))
            );
            assert!(
                nodes
                    .iter()
                    .any(|node| node.value() == Some("2 possible causes"))
            );
        }
    });
    visual.simulate_keystrokes("escape");
    visual.run_until_parked();
    visual.update(|window, cx| assert!(!window.has_active_dialog(cx)));
}
