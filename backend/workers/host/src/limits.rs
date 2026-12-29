// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

/// Maximum JSON payload shared by the Rust host and the native reader.
pub(crate) const MAX_FRAME: usize = 16 * 1024 * 1024;
/// Reserve room for the tile request and trace fields in a snapshot retry.
pub const MAX_SNAPSHOT_BYTES: usize = 12 * 1024 * 1024;

const _: () = assert!(MAX_SNAPSHOT_BYTES < MAX_FRAME);
