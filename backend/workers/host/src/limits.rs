// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

pub(crate) const MAX_FRAME: usize = 16 * 1024 * 1024;
pub const MAX_SNAPSHOT_BYTES: usize = 12 * 1024 * 1024;

const _: () = assert!(MAX_SNAPSHOT_BYTES < MAX_FRAME);
