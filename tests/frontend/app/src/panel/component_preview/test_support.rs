// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::{Role, Window, accessibility_snapshots};
use gpui::{FocusHandle, KeyDownEvent, KeyUpEvent, Keystroke, VisualTestContext};

pub(super) fn focus_first(window: &mut VisualTestContext) -> FocusHandle {
    window.update(|window, cx| {
        window.focus_next(cx);
        window.draw(cx).clear(cx);
        window.focused(cx).unwrap()
    })
}

pub(super) fn press_key(window: &mut VisualTestContext, key: &str) {
    let keystroke =
        window.update(|_, cx| Keystroke::parse_with_os(key, cx.platform_info().os).unwrap());
    window.simulate_event(KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    window.simulate_event(KeyUpEvent { keystroke });
}

pub(super) fn has_role(window: &Window, role: Role) -> bool {
    accessibility_snapshots(window)
        .iter()
        .any(|snapshot| snapshot.role() == Some(role) && snapshot.visible())
}
