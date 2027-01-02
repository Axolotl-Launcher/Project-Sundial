// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod install_marker;

#[cfg(target_os = "macos")]
pub use install_marker::application_bundle;
pub use install_marker::{
    FILE_NAME, InstallMarker, MAX_BYTES, SCHEMA_VERSION, install_directory, launcher_executable,
    marker_path,
};
