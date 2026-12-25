// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! macOS entry point. The host owns process bootstrap and the frontend owns UI.
//!
//! The macOS bundle layout (Info.plist, icon, code signing) is produced around
//! this binary; see `packaging/macos`.

fn main() -> std::process::ExitCode {
    axlauncher_host::run()
}
