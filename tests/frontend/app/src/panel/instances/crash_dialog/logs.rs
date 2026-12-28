// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{Palette, WindowOptions, kit};
use gpui::{TestAppContext, VisualTestContext};

#[test]
fn opens_matching_log_and_copies_only_filtered_lines() -> gpui::Result<()> {
    let app = TestAppContext::single();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Light.install(cx);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| Reader::empty(window, cx))
        })
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    window.update(|w, cx| {
        view.update(cx, |reader, cx| {
            reader.loaded(
                vec![
                    File::from(LogPreview {
                        name: "console.log".into(),
                        text: "starting".into(),
                        evidence_line: None,
                    }),
                    File::from(LogPreview {
                        name: "crash-report.txt".into(),
                        text: "first\nERROR [player]\nlast".into(),
                        evidence_line: Some(2),
                    }),
                ],
                cx,
            );
            assert_eq!(reader.selected, 1);
            assert_eq!(reader.files[1].evidence, Some(1));
            reader.toggle_search(w, cx);
        });
    });
    window.run_until_parked();
    window.update(|w, cx| w.draw(cx).clear(cx));
    window.simulate_keystrokes("e r r o r");
    window.run_until_parked();
    window.update(|w, cx| {
        w.draw(cx).clear(cx);
        let reader = view.read(cx);
        assert_eq!(reader.visible, [1]);
        assert_eq!(reader.visible_text(), "ERROR [player]");
    });
    app.quit();
    Ok(())
}

#[test]
fn runtime_crash_keeps_log_and_actions_in_the_viewport() -> gpui::Result<()> {
    use super::super::{Attempt, Guide, view};
    use axlauncher_core::desktop::launching::{CrashKind, LaunchOutcome};
    use axlauncher_ui::{accessibility_snapshots, size};
    let app = TestAppContext::single();
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Dark.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Empty))
    })?;
    let mut visual = VisualTestContext::from_window(handle, &app);
    visual.update(|window, cx| {
        let guide = Guide {
            label: "Long modpack name ".repeat(12),
            reason: "Abnormal exit".into(),
            attempt: Attempt::new(None, LaunchOutcome::Crashed(CrashKind::AbnormalExit)),
            action: std::rc::Rc::new(|_, _, _| {}),
            report: None,
        };
        let reader = cx.new(|cx| Reader::empty(window, cx));
        reader.update(cx, |reader, cx| {
            reader.loaded(
                vec![File::from(LogPreview {
                    name: "latest.log".into(),
                    text: "line\n".repeat(1000),
                    evidence_line: None,
                })],
                cx,
            );
        });
        view::show(guide, Some(reader), window, cx);
    });
    for (width, height) in [(1128., 720.), (640., 550.), (420., 540.)] {
        visual.simulate_resize(size(px(width), px(height)));
        visual.run_until_parked();
        visual.update(|w, cx| {
            w.draw(cx).clear(cx);
            assert!(
                accessibility_snapshots(w)
                    .iter()
                    .any(|n| n.value() == Some(tr(cx, "crash.game-title")))
            );
        });
        for selector in ["crash-reader", "crash-actions"] {
            let bounds = visual.debug_bounds(selector).unwrap();
            assert!(bounds.size.height > px(20.), "{selector} {bounds:?}");
            assert!(
                bounds.bottom() <= px(height) && bounds.right() <= px(width),
                "{selector} {bounds:?}"
            );
        }
    }
    app.quit();
    Ok(())
}

struct Empty;

impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div()
    }
}
