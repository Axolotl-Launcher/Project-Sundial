// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#[cfg(target_os = "linux")]
mod drop_text;

fn main() -> std::process::ExitCode {
    #[cfg(target_os = "linux")]
    axlauncher_host::install_drop_reader(drop_text::reader);
    axlauncher_host::run()
}
