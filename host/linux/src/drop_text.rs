// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_host::{DropRead, DropWindow, take_drop_text};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

pub(super) fn reader(window: &DropWindow) -> Option<DropRead> {
    let id = match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Xcb(handle) => handle.window.get(),
        RawWindowHandle::Xlib(handle) => u32::try_from(handle.window).ok()?,
        _ => return None,
    };
    Some(Box::new(move || take_drop_text(id)))
}
