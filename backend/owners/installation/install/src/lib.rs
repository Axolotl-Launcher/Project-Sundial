// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Shared installation planning, catalogs and local readiness.

pub mod assets;
pub mod auth_agent;
pub mod loader;
pub mod prepare;
pub mod processors;
pub mod vanilla;

// Cargo Shear scans imports inside the crate but misses the mirrored tests.
#[cfg(test)]
use tempfile as test_tempfile;
