// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{Palette, WindowExt, WindowOptions, kit};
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
                    File::inline("console.log".into(), "starting".into(), None),
                    File::inline(
                        "crash-report.txt".into(),
                        "first\nERROR [player]\nlast".into(),
                        Some(2),
                    ),
                ],
                cx,
            );
            assert_eq!(reader.selected, 1);
            assert_eq!(reader.files[1].evidence(), Some(1));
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
        assert_eq!(reader.row_count(), 1);
        assert_eq!(reader.line_index(0), Some(1));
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
            status: crate::launches::Launch::Crashed {
                kind: CrashKind::AbnormalExit,
                exit: None,
            },
            attempt: Attempt::new(None, LaunchOutcome::Crashed(CrashKind::AbnormalExit)),
            action: Some(std::rc::Rc::new(|_, _, _| {})),
            report: None,
        };
        let reader = cx.new(|cx| Reader::empty(window, cx));
        reader.update(cx, |reader, cx| {
            reader.loaded(
                vec![File::inline(
                    "latest.log".into(),
                    "line\n".repeat(1000),
                    None,
                )],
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

fn open_reader(files: Vec<File>, window: &mut Window, cx: &mut App) -> Entity<Reader> {
    use super::super::{Attempt, Guide, view};
    use axlauncher_core::desktop::launching::{CrashKind, LaunchOutcome};
    let guide = Guide {
        label: "Profile".into(),
        status: crate::launches::Launch::Crashed {
            kind: CrashKind::AbnormalExit,
            exit: None,
        },
        attempt: Attempt::new(None, LaunchOutcome::Crashed(CrashKind::AbnormalExit)),
        action: Some(std::rc::Rc::new(|_, _, _| {})),
        report: None,
    };
    let reader = cx.new(|cx| Reader::empty(window, cx));
    reader.update(cx, |reader, cx| reader.loaded(files, cx));
    view::show(guide, Some(reader.clone()), window, cx);
    reader
}

pub(super) fn reader_window() -> gpui::Result<(TestAppContext, VisualTestContext, Entity<Reader>)> {
    reader_window_with(vec![
        File::inline("console.log".into(), "Starting\nERROR console".into(), None),
        File::inline(
            "latest.log".into(),
            "first\r\nERROR [player]\r\ncontext\nError 模组\nlast".into(),
            Some(2),
        ),
    ])
}

pub(super) fn reader_window_with(
    files: Vec<File>,
) -> gpui::Result<(TestAppContext, VisualTestContext, Entity<Reader>)> {
    let app = TestAppContext::single();
    let (handle, _) = axlauncher_ui::test_window!(&app, |cx| {
        Palette::Light.install(cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Empty))
    })?;
    let mut window = VisualTestContext::from_window(handle, &app);
    let reader = window.update(|window, cx| open_reader(files, window, cx));
    draw(&mut window);
    Ok((app, window, reader))
}

pub(super) fn draw(window: &mut VisualTestContext) {
    window.run_until_parked();
    window.update(|w, cx| w.draw(cx).clear(cx));
}

#[test]
fn keyboard_filter_cycles_matches_and_escape_returns_to_diagnosis() -> gpui::Result<()> {
    let (app, mut window, reader) = reader_window()?;
    window.simulate_keystrokes("secondary-f");
    draw(&mut window);
    window.simulate_keystrokes("e r r");
    draw(&mut window);
    app.read(|cx| {
        let reader = reader.read(cx);
        assert_eq!(reader.visible_text(), "ERROR [player]\nError 模组");
        assert_eq!(reader.current, 0);
    });
    window.simulate_keystrokes("enter");
    draw(&mut window);
    assert_eq!(app.read(|cx| reader.read(cx).current), 1);
    window.simulate_keystrokes("shift-enter");
    draw(&mut window);
    assert_eq!(app.read(|cx| reader.read(cx).current), 0);
    window.simulate_keystrokes("escape");
    draw(&mut window);
    window.update(|w, cx| {
        assert!(w.has_active_dialog(cx));
        let reader = reader.read(cx);
        assert!(!reader.searching);
        assert_eq!(reader.row_count(), 5);
        assert_eq!(reader.anchor.map(|hit| hit.line), Some(1));
    });
    window.simulate_keystrokes("escape");
    draw(&mut window);
    window.update(|w, cx| assert!(!w.has_active_dialog(cx)));
    app.quit();
    Ok(())
}

#[test]
fn switching_logs_and_revealing_evidence_supersede_pending_filters() -> gpui::Result<()> {
    let (app, mut window, reader) = reader_window()?;
    let console = File::deferred("console.log".into(), None, || {
        Lines::new(format!("{}ERROR console", "line\n".repeat(5000)))
    });
    window.update(|window, cx| {
        reader.update(cx, |reader, cx| {
            reader.files[0] = console;
            reader.focus_search(window, cx);
            reader
                .input
                .update(cx, |input, cx| input.set_value(" ERROR ", window, cx));
            reader.filter(cx);
            reader.select(0, cx);
            assert_eq!(reader.row_count(), 0);
        });
    });
    draw(&mut window);
    assert_eq!(
        app.read(|cx| reader.read(cx).visible_text()),
        "ERROR console"
    );
    window.update(|_, cx| {
        reader.update(cx, |reader, cx| {
            reader.filter(cx);
            reader.reveal(
                LogLocation {
                    name: "latest.log",
                    line: 4,
                },
                cx,
            );
        })
    });
    draw(&mut window);
    app.read(|cx| {
        let reader = reader.read(cx);
        assert_eq!(reader.anchor.map(|hit| hit.line), Some(3));
        assert_eq!(
            reader.visible_text(),
            "first\nERROR [player]\ncontext\nError 模组\nlast"
        );
    });
    app.quit();
    Ok(())
}

#[cfg(debug_assertions)]
#[test]
fn compact_tabs_move_in_order_and_keep_the_footer_stationary() -> gpui::Result<()> {
    use axlauncher_mode::{
        Mode::{Balanced, Performance},
        ModeSource,
        MotionPreference::{Reduced, Standard},
    };
    use axlauncher_ui::{Modifiers, accessibility_snapshots, mode, size};
    let (app, mut window, _reader) = reader_window()?;
    app.update(|cx| mode::install_mode_runtime(cx, ModeSource::new(Balanced), Standard));
    window.simulate_resize(size(px(720.), px(560.)));
    let frame = |window: &mut VisualTestContext, ms| {
        app.executor()
            .advance_clock(std::time::Duration::from_millis(ms));
        window.run_until_parked();
        window.update(|w, cx| {
            w.simulate_next_frame(cx);
            w.draw(cx).clear(cx);
        });
        window.debug_bounds("crash-tab-body").unwrap().origin.x
    };
    let rest = frame(&mut window, 0);
    let actions = window.debug_bounds("crash-actions").unwrap();
    for (key, current, preference, direction) in [
        ("crash.guide", Balanced, Standard, Some(1.)),
        ("crash.diagnosis", Performance, Standard, None),
        ("crash.guide", Balanced, Reduced, None),
        ("crash.diagnosis", Balanced, Standard, Some(-1.)),
    ] {
        app.update(|cx| {
            mode::set_motion_preference(cx, preference);
            mode::set_mode(cx, current);
        });
        let tab = window.update(|w, cx| {
            accessibility_snapshots(w)
                .into_iter()
                .find(|n| n.visible() && n.label() == Some(tr(cx, key)))
                .expect("compact tab")
                .bounds()
                .center()
        });
        window.simulate_click(tab, Modifiers::default());
        frame(&mut window, 0);
        let distance = frame(&mut window, 30) - rest;
        if let Some(direction) = direction {
            assert!(distance * direction > px(0.), "{key} moved {distance:?}");
        } else {
            assert_eq!(distance, px(0.));
        }
        assert_eq!(actions, window.debug_bounds("crash-actions").unwrap());
        assert_eq!(frame(&mut window, 350), rest);
    }
    app.quit();
    Ok(())
}

#[cfg(debug_assertions)]
#[test]
fn short_window_gives_search_room_without_moving_the_actions() -> gpui::Result<()> {
    let (app, mut window, reader) = reader_window()?;
    window.simulate_resize(axlauncher_ui::size(px(420.), px(540.)));
    draw(&mut window);
    let summary = window.debug_bounds("crash-summary").unwrap();
    let buttons = window.debug_bounds("crash-actions").unwrap();
    let normal = window.debug_bounds("crash-log-area").unwrap();
    assert!(summary.size.height > px(10.), "{summary:?}");
    window.simulate_keystrokes("secondary-f");
    draw(&mut window);
    window.simulate_keystrokes("e r r");
    draw(&mut window);
    let area = window.debug_bounds("crash-log-area").unwrap();
    assert!(area.size.height >= px(96.), "{area:?}");
    assert!(window.debug_bounds("crash-summary").is_none());
    assert_eq!(buttons, window.debug_bounds("crash-actions").unwrap());
    assert_eq!(app.read(|cx| reader.read(cx).row_count()), 2);
    window.simulate_keystrokes("escape");
    draw(&mut window);
    assert_eq!(summary, window.debug_bounds("crash-summary").unwrap());
    assert_eq!(normal, window.debug_bounds("crash-log-area").unwrap());
    assert_eq!(buttons, window.debug_bounds("crash-actions").unwrap());
    app.quit();
    Ok(())
}

#[test]
fn opening_and_filtering_loads_only_the_selected_file_once() -> gpui::Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let (app, mut window, reader) = reader_window()?;
    let reads = Arc::new(AtomicUsize::new(0));
    let count = reads.clone();
    let slow = File::deferred("debug.log".into(), None, move || {
        count.fetch_add(1, Ordering::Relaxed);
        Lines::new("hello\nERROR in debug".into())
    });
    let primary = File::deferred("latest.log".into(), Some(2), || {
        Lines::new("first\nERROR in latest".into())
    });
    window.update(|window, cx| {
        reader.update(cx, |reader, cx| {
            reader.loaded(vec![slow, primary], cx);
            reader.focus_search(window, cx);
            reader
                .input
                .update(cx, |input, cx| input.set_value("error", window, cx));
            assert_eq!(reader.row_count(), 0);
            assert!(reader.visible_text().is_empty());
        });
    });
    draw(&mut window);
    assert_eq!(reads.load(Ordering::Relaxed), 0);
    assert_eq!(
        app.read(|cx| reader.read(cx).visible_text()),
        "ERROR in latest"
    );
    window.update(|_, cx| {
        reader.update(cx, |reader, cx| {
            reader.select(0, cx);
            reader.select(1, cx);
        });
    });
    draw(&mut window);
    assert_eq!(
        app.read(|cx| reader.read(cx).visible_text()),
        "ERROR in latest"
    );
    window.update(|_, cx| reader.update(cx, |r, cx| r.select(0, cx)));
    draw(&mut window);
    assert_eq!(
        app.read(|cx| reader.read(cx).visible_text()),
        "ERROR in debug"
    );
    assert_eq!(reads.load(Ordering::Relaxed), 1);
    app.quit();
    Ok(())
}
