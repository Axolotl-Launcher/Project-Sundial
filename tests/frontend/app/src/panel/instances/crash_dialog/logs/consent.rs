// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::tests::{draw, reader_window};
use super::tr;
use axlauncher_ui::{Modifiers, WindowExt, accessibility_snapshots, px, size};

fn show_consent(reader: &mut super::Reader, cx: &mut axlauncher_ui::Context<'_, super::Reader>) {
    reader.confirming_share = true;
    cx.notify();
}

#[test]
fn inline_consent_cancels_without_closing_the_guide_or_filter() -> gpui::Result<()> {
    let (app, mut window, reader) = reader_window()?;
    window.simulate_resize(size(px(420.), px(540.)));
    window.simulate_keystrokes("secondary-f");
    draw(&mut window);
    let ask = || app.update(|cx| reader.update(cx, show_consent));
    ask();
    draw(&mut window);
    let cancel = window.update(|w, cx| {
        let nodes = accessibility_snapshots(w);
        let button = |key| {
            nodes
                .iter()
                .find(|node| node.visible() && node.label() == Some(tr(cx, key)))
                .unwrap_or_else(|| panic!("missing {key}"))
                .bounds()
        };
        let confirm = button("log-share.confirm");
        let cancel = button("crash.cancel");
        assert!(confirm.right() <= cancel.left());
        assert!(cancel.right() <= px(420.));
        assert!(cancel.bottom() <= px(540.));
        cancel.center()
    });
    window.simulate_click(cancel, Modifiers::default());
    draw(&mut window);
    assert!(!app.read(|cx| reader.read(cx).confirming_share));
    ask();
    draw(&mut window);
    window.simulate_keystrokes("escape");
    draw(&mut window);
    window.update(|w, cx| {
        assert!(w.has_active_dialog(cx));
        let reader = reader.read(cx);
        assert!(!reader.confirming_share);
        assert!(reader.search_open());
    });
    ask();
    window.update(|_, cx| reader.update(cx, |reader, cx| reader.select(0, cx)));
    assert!(!app.read(|cx| reader.read(cx).confirming_share));
    app.quit();
    Ok(())
}
