// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

pub mod assets;
pub mod auth_agent;
pub mod loader;
pub mod prepare;
pub mod processors;
pub mod vanilla;

#[cfg(test)]
use tempfile as test_tempfile;
