// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{GameWindow, WindowProbe, game_class};
use std::io;

pub(super) fn visible_windows(pids: &[u32]) -> io::Result<WindowProbe> {
    let windows = axlauncher_host_shell::windows::visible_windows(pids)?
        .into_iter()
        .filter(|window| game_class(&window.class_name))
        .map(|window| GameWindow {
            pid: window.token.pid(),
            title: Some(window.title),
            token: window.token,
        })
        .collect();
    Ok(WindowProbe::Windows(windows))
}

pub(super) fn request_close(window: &GameWindow) -> io::Result<()> {
    axlauncher_host_shell::windows::request_close(&window.token)
}

#[cfg(all(test, windows))]
#[path = "../../../../tests/backend/owners/game_window/src/windows.rs"]
mod tests;
