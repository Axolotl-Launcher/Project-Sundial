// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Linux entry point. The host owns process bootstrap and the frontend owns UI.

fn main() -> std::process::ExitCode {
    axlauncher_host::run()
}
