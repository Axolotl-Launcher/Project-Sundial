// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::File;
use super::super::tests::{draw, reader_window, reader_window_with};
use axlauncher_ui::{ScrollStrategy, accessibility_snapshots, px, size};
use gpui::VisualTestContext;

fn on_screen(window: &mut VisualTestContext, text: &str) -> bool {
    let area = window.debug_bounds("crash-log-area").unwrap();
    window.update(|w, _| {
        accessibility_snapshots(w).iter().any(|node| {
            node.value() == Some(text) && node.visible() && area.contains(&node.bounds().center())
        })
    })
}

#[test]
fn shrinking_the_log_keeps_visible_evidence_but_respects_manual_scrolling() -> gpui::Result<()> {
    let (app, mut window, reader) = reader_window()?;
    let large = size(px(1128.), px(780.));
    let small = size(px(720.), px(560.));
    window.simulate_resize(large);
    window.update(|_, cx| {
        reader.update(cx, |reader, cx| {
            let file = File::inline(
                "latest.log".to_owned(),
                format!(
                    "start\n{}evidence\n{}",
                    "setup\n".repeat(40),
                    "after\n".repeat(40)
                ),
                Some(42),
            );
            reader.loaded(vec![file], cx);
        });
    });
    draw(&mut window);
    assert!(on_screen(&mut window, "evidence"));
    window.simulate_resize(small);
    draw(&mut window);
    assert!(on_screen(&mut window, "evidence"));
    window.simulate_resize(large);
    draw(&mut window);
    window.update(|_, cx| {
        reader
            .read(cx)
            .scroll
            .scroll_to_item_strict(0, ScrollStrategy::Top);
    });
    draw(&mut window);
    assert!(on_screen(&mut window, "start"));
    window.simulate_resize(small);
    draw(&mut window);
    assert!(on_screen(&mut window, "start"));
    assert!(!on_screen(&mut window, "evidence"));
    app.quit();
    Ok(())
}

#[test]
fn filter_motion_respects_live_mode_changes_and_finishes_when_idle() -> gpui::Result<()> {
    use axlauncher_mode::{Mode, ModeSource, MotionPreference};
    use axlauncher_ui::mode;
    let (app, mut window, reader) = reader_window()?;
    app.update(|cx| {
        mode::install_mode_runtime(
            cx,
            ModeSource::new(Mode::Performance),
            MotionPreference::Standard,
        )
    });
    let frame = |window: &mut VisualTestContext, ms| {
        app.executor()
            .advance_clock(std::time::Duration::from_millis(ms));
        window.run_until_parked();
        window.update(|w, cx| {
            w.simulate_next_frame(cx);
            w.draw(cx).clear(cx);
        });
        window.debug_bounds("crash-log-area").unwrap().top()
    };
    let collapsed = frame(&mut window, 0);
    window.simulate_keystrokes("secondary-f");
    let expanded = frame(&mut window, 0);
    assert!(expanded > collapsed);
    window.simulate_keystrokes("escape");
    assert_eq!(frame(&mut window, 0), collapsed);

    app.update(|cx| assert!(mode::set_mode(cx, Mode::Balanced)));
    frame(&mut window, 0);
    window.simulate_keystrokes("secondary-f");
    frame(&mut window, 0);
    window.simulate_keystrokes("e");
    let midway = frame(&mut window, 55);
    assert!(
        collapsed < midway && midway < expanded,
        "{collapsed:?} {midway:?} {expanded:?}"
    );
    window.simulate_keystrokes("r r");
    assert_eq!(frame(&mut window, 250), expanded);
    let input = window.debug_bounds("crash-filter-input").unwrap();
    assert!(input.size.width > px(180.), "{input:?}");
    app.read(|cx| assert_eq!(reader.read(cx).input.read(cx).value(), "err"));
    assert_eq!(app.read(|cx| reader.read(cx).row_count()), 2);
    window.simulate_keystrokes("escape");
    frame(&mut window, 0);
    assert_eq!(frame(&mut window, 250), collapsed);
    frame(&mut window, 250);
    window.update(|w, cx| assert_eq!(w.simulate_next_frame(cx), 0));
    app.quit();
    Ok(())
}

#[test]
fn large_log_search_waits_for_the_last_edit_before_enabling_copy() -> gpui::Result<()> {
    let (app, mut window, reader) = reader_window()?;
    let clock = app.executor();
    window.update(|_, cx| {
        let file = File::inline(
            "latest.log".into(),
            format!("{}\nERROR final", "Entry\n".repeat(90_000)),
            None,
        );
        reader.update(cx, |reader, cx| reader.loaded(vec![file], cx));
    });
    draw(&mut window);
    window.simulate_keystrokes("secondary-f");
    draw(&mut window);
    for keys in ["e", "r r", "o r"] {
        window.simulate_keystrokes(keys);
        draw(&mut window);
        clock.advance_clock(std::time::Duration::from_millis(35));
        draw(&mut window);
        app.read(|cx| {
            let reader = reader.read(cx);
            assert!(reader.filter_task.is_some());
            assert_eq!(reader.row_count(), 0);
            assert!(reader.visible_text().is_empty());
        });
    }
    clock.advance_clock(std::time::Duration::from_millis(100));
    draw(&mut window);
    app.read(|cx| {
        let reader = reader.read(cx);
        assert!(reader.filter_task.is_none());
        assert_eq!(reader.row_count(), 1);
        assert_eq!(reader.visible_text(), "ERROR final");
    });
    app.quit();
    Ok(())
}

#[test]
fn copy_confirmation_resets_on_a_new_filter_and_after_its_timeout() -> gpui::Result<()> {
    let (app, mut window, reader) = reader_window()?;
    window.update(|_, cx| reader.update(cx, super::Reader::copy_visible));
    draw(&mut window);
    app.read(|cx| assert!(reader.read(cx).copied.is_some()));
    window.simulate_keystrokes("secondary-f");
    draw(&mut window);
    window.simulate_keystrokes("e r r");
    draw(&mut window);
    app.read(|cx| assert!(reader.read(cx).copied.is_none()));
    window.update(|_, cx| {
        reader.update(cx, super::Reader::copy_visible);
        assert_eq!(
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .as_deref(),
            Some("ERROR [player]\nError 模组")
        );
    });
    draw(&mut window);
    app.read(|cx| assert!(reader.read(cx).copied.is_some()));
    app.executor()
        .advance_clock(std::time::Duration::from_secs(3));
    draw(&mut window);
    app.read(|cx| assert!(reader.read(cx).copied.is_none()));
    app.quit();
    Ok(())
}

#[test]
fn opening_a_clue_from_troubleshooting_reveals_the_log_in_compact_layout() -> gpui::Result<()> {
    use axlauncher_core::desktop::diagnostics::LogLocation;
    use axlauncher_ui::Modifiers;
    let (app, mut window, reader) = reader_window()?;
    window.simulate_resize(size(px(720.), px(560.)));
    draw(&mut window);
    let tab = window.update(|w, cx| {
        accessibility_snapshots(w)
            .into_iter()
            .find(|node| node.visible() && node.label() == Some(crate::i18n::tr(cx, "crash.guide")))
            .expect("troubleshooting tab")
            .bounds()
            .center()
    });
    window.simulate_click(tab, Modifiers::default());
    draw(&mut window);
    assert!(window.debug_bounds("crash-reader").is_none());
    window.update(|window, cx| {
        reader.update(cx, |reader, cx| {
            reader.reveal(
                LogLocation {
                    name: "console.log",
                    line: 2,
                },
                cx,
            )
        });
        window.refresh();
    });
    draw(&mut window);
    assert!(on_screen(&mut window, "ERROR console"));
    app.read(|cx| assert_eq!(reader.read(cx).anchor.map(|hit| hit.line), Some(1)));
    app.quit();
    Ok(())
}

#[test]
fn the_match_counter_and_keyboard_jump_to_the_selected_unfiltered_line() -> gpui::Result<()> {
    let (app, mut window, reader) = reader_window()?;
    window.simulate_resize(size(px(720.), px(560.)));
    draw(&mut window);
    window.simulate_keystrokes("secondary-f");
    draw(&mut window);
    window.simulate_keystrokes("e r r enter");
    draw(&mut window);
    window.simulate_keystrokes("secondary-enter");
    draw(&mut window);
    app.read(|cx| {
        let reader = reader.read(cx);
        assert!(!reader.search_open());
        assert_eq!(reader.anchor.map(|hit| hit.line), Some(3));
        assert_eq!(reader.row_count(), 5);
    });
    assert!(on_screen(&mut window, "Error 模组"));
    window.simulate_keystrokes("secondary-f");
    draw(&mut window);
    window.simulate_keystrokes("z z z secondary-enter");
    draw(&mut window);
    app.read(|cx| {
        assert!(reader.read(cx).search_open());
        assert_eq!(reader.read(cx).row_count(), 0);
    });
    window.simulate_keystrokes("secondary-f");
    draw(&mut window);
    window.simulate_keystrokes("p l a y");
    draw(&mut window);
    let counter = window.debug_bounds("crash-match-count").unwrap();
    window.simulate_click(counter.center(), axlauncher_ui::Modifiers::default());
    draw(&mut window);
    app.read(|cx| {
        let reader = reader.read(cx);
        assert!(!reader.search_open());
        assert_eq!(reader.anchor.map(|hit| hit.line), Some(1));
    });
    app.quit();
    Ok(())
}

#[test]
fn a_silent_exit_explains_the_missing_log_without_capturing_search() -> gpui::Result<()> {
    let (app, mut window, reader) = reader_window_with(Vec::new())?;
    for viewport in [size(px(720.), px(560.)), size(px(1100.), px(760.))] {
        window.simulate_resize(viewport);
        draw(&mut window);
        window.simulate_keystrokes("secondary-f");
        draw(&mut window);
        assert!(window.debug_bounds("crash-reader").is_none());
        assert!(window.debug_bounds("crash-actions").is_some());
        window.update(|w, cx| {
            assert!(!reader.read(cx).search_open());
            let message = crate::i18n::tr(cx, "crash.no-log-output");
            assert!(
                accessibility_snapshots(w)
                    .iter()
                    .any(|node| node.visible() && node.value() == Some(message))
            );
        });
    }
    app.quit();
    Ok(())
}
