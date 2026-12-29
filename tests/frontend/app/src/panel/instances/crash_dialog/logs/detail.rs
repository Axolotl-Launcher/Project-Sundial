// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{PAGE_BYTES, excerpt, page_text};

#[test]
fn long_lines_preview_the_matching_text_and_page_without_cutting_scalars() {
    let short = "[Stdout] [12:43:01] [main/ERROR]: example";
    assert_eq!(excerpt(short, short.find("ERROR").unwrap()), short);
    let line = format!("{}{}", "a".repeat(PAGE_BYTES - 1), "🌐模组".repeat(2000));
    let offset = line.rfind("模组").unwrap();
    let preview = excerpt(&line, offset);
    assert!(preview.starts_with('…') && preview.ends_with("模组"));
    let pages: String = (0..line.len().div_ceil(PAGE_BYTES))
        .map(|page| page_text(&line, page))
        .collect();
    assert_eq!(line, pages);
    assert_eq!(page_text("", 0), "");
}

#[test]
fn filtered_row_opens_a_copyable_line_and_jumps_back_to_context() -> gpui::Result<()> {
    use super::super::tests::{draw, reader_window};
    use axlauncher_ui::{Modifiers, WindowExt, accessibility_snapshots, px, size};

    let (app, mut window, reader) = reader_window()?;
    window.simulate_resize(size(px(1128.), px(720.)));
    window.simulate_keystrokes("secondary-f");
    draw(&mut window);
    window.simulate_keystrokes("e r r");
    draw(&mut window);
    let matching = window.update(|w, _| {
        accessibility_snapshots(w)
            .into_iter()
            .find(|node| {
                node.visible()
                    && node
                        .label()
                        .is_some_and(|label| label.contains("Error 模组"))
            })
            .expect("matching log line")
            .bounds()
            .center()
    });
    window.simulate_click(matching, Modifiers::default());
    draw(&mut window);
    for key in ["crash.copy-line", "crash.context"] {
        let point = window.update(|w, cx| {
            accessibility_snapshots(w)
                .into_iter()
                .find(|node| node.visible() && node.label() == Some(super::tr(cx, key)))
                .unwrap_or_else(|| panic!("missing {key}"))
                .bounds()
                .center()
        });
        window.simulate_click(point, Modifiers::default());
        draw(&mut window);
    }
    window.update(|w, cx| {
        assert!(w.has_active_dialog(cx));
        assert_eq!(
            cx.read_from_clipboard()
                .and_then(|item| item.text())
                .as_deref(),
            Some("Error 模组")
        );
        let reader = reader.read(cx);
        assert_eq!(reader.row_count(), 5);
        assert_eq!(reader.anchor, Some(3));
        assert!(!reader.searching);
    });
    app.quit();
    Ok(())
}
