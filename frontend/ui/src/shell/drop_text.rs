// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! GPUI 0.3 delivers external text as an empty ExternalPaths on X11.
//! Read only the XDND property delivered to this window, never the clipboard.

use crate::Window;

#[cfg(target_os = "linux")]
pub fn drop_window(window: &Window) -> Option<u32> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Xcb(handle) => Some(handle.window.get()),
        RawWindowHandle::Xlib(handle) => u32::try_from(handle.window).ok(),
        _ => None,
    }
}

#[cfg(not(target_os = "linux"))]
pub fn drop_window(_: &Window) -> Option<u32> {
    None
}
