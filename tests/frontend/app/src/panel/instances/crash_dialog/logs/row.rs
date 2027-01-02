// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::tests::{draw, reader_window};
use axlauncher_ui::{Modifiers, Role, WindowExt, accessibility_snapshots, px, size};
use gpui::VisualTestContext;

fn click_log_text(window: &mut VisualTestContext, text: &str) {
    let area = window.debug_bounds("crash-log-area").unwrap();
    let matching = window.update(|w, _| {
        let nodes = accessibility_snapshots(w);
        assert!(!nodes.iter().any(|node| {
            node.visible()
                && node.role() == Some(Role::Button)
                && area.contains(&node.bounds().center())
        }));
        nodes
            .iter()
            .find(|node| {
                node.visible() && node.role() == Some(Role::Label) && node.value() == Some(text)
            })
            .expect("matching log line")
            .bounds()
            .center()
    });
    assert!(area.contains(&matching));
    window.simulate_click(matching, Modifiers::default());
}

#[test]
fn clicking_a_log_row_leaves_the_reader_and_search_in_place() -> gpui::Result<()> {
    let (app, mut window, reader) = reader_window()?;
    window.simulate_resize(size(px(1128.), px(720.)));
    for filtered in [false, true] {
        if filtered {
            window.simulate_keystrokes("secondary-f");
            draw(&mut window);
            window.simulate_keystrokes("e r r");
        }
        draw(&mut window);
        click_log_text(&mut window, "Error 模组");
        draw(&mut window);
        app.read(|cx| {
            let reader = reader.read(cx);
            assert_eq!(reader.searching, filtered);
            assert_eq!(reader.row_count(), if filtered { 2 } else { 5 });
            assert_eq!(reader.current, 0);
            assert_eq!(reader.anchor.map(|hit| hit.line), Some(1));
        });
    }
    window.simulate_keystrokes("escape");
    draw(&mut window);
    window.update(|w, cx| {
        assert!(w.has_active_dialog(cx));
        assert!(!reader.read(cx).searching);
    });
    window.simulate_keystrokes("escape");
    draw(&mut window);
    window.update(|w, cx| assert!(!w.has_active_dialog(cx)));
    app.quit();
    Ok(())
}

#[test]
fn scroll_long_log_rows_together_and_reset_on_search_or_file_change() -> gpui::Result<()> {
    use super::super::{File, tests::reader_window_with};
    use gpui::{ScrollDelta, ScrollEvent, point};

    let trace = format!("error in {} at line 117", "package.".repeat(32));
    let (app, mut window, reader) = reader_window_with(vec![
        File::inline(
            "latest.log".into(),
            format!("start\nerr\n{trace}\nend"),
            None,
        ),
        File::inline("console.log".into(), trace.clone(), None),
    ])?;
    window.simulate_resize(size(px(640.), px(550.)));
    draw(&mut window);
    let offset = || {
        app.read(|cx| {
            let reader = reader.read(cx);
            let scroll = reader
                .matches
                .as_ref()
                .map_or(&reader.scroll, |_| &reader.filtered_scroll);
            scroll.0.borrow().base_handle.offset().x
        })
    };
    let pan = |window: &mut VisualTestContext| {
        let position = window.debug_bounds("crash-log-area").unwrap().center();
        window.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(-120.), px(0.))),
            ..Default::default()
        });
        draw(window);
        assert!(offset() < px(0.), "Long text should scroll horizontally");
    };
    pan(&mut window);
    window.simulate_keystrokes("secondary-f");
    draw(&mut window);
    window.simulate_keystrokes("e r r");
    draw(&mut window);
    assert_eq!(offset(), px(0.));
    pan(&mut window);
    window.simulate_keystrokes("o r");
    draw(&mut window);
    assert_eq!(offset(), px(0.));
    app.read(|cx| assert_eq!(reader.read(cx).visible_text(), trace));
    window.simulate_keystrokes("escape");
    draw(&mut window);
    assert!(
        offset() < px(0.),
        "Dismissal restores the original viewport"
    );
    window.update(|_, cx| reader.update(cx, |reader, cx| reader.select(1, cx)));
    draw(&mut window);
    assert_eq!(offset(), px(0.));
    app.quit();
    Ok(())
}

#[test]
fn showing_context_keeps_a_deep_match_in_view_and_preserves_full_copy() -> gpui::Result<()> {
    use super::super::{File, tests::reader_window_with};

    let line = format!("{}needle 模组参数", "渲染🌐".repeat(400));
    let text = format!("before\n{line}\nafter");
    let (app, mut window, reader) =
        reader_window_with(vec![File::inline("latest.log".into(), text.clone(), None)])?;
    window.simulate_resize(size(px(640.), px(550.)));
    draw(&mut window);
    window.simulate_keystrokes("secondary-f");
    draw(&mut window);
    window.simulate_keystrokes("n e e d l e");
    draw(&mut window);
    app.read(|cx| assert_eq!(reader.read(cx).visible_text(), line));
    window.simulate_keystrokes("secondary-enter");
    draw(&mut window);
    window.update(|w, cx| {
        let reader = reader.read(cx);
        assert!(!reader.search_open());
        assert_eq!(reader.visible_text(), text);
        let nodes = accessibility_snapshots(w);
        for fragment in ["before", "needle 模组参数", "after"] {
            assert!(
                nodes.iter().any(|node| node.visible()
                    && node.value().is_some_and(|value| value.contains(fragment))),
                "{fragment}"
            );
        }
    });
    app.quit();
    Ok(())
}
