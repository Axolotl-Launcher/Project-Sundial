// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#[cfg(test)]
#[path = "../../../tests/support/marked_child.rs"]
mod marked_child;

pub mod desktop;
pub mod host_bootstrap;
mod launch_accounts;
mod secrets;

pub const BRAND_NAME: &str = "Axolotl-2.0";
