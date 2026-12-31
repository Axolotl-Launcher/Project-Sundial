// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::atomic::{AtomicBool, AtomicU64};

#[derive(Debug, Default)]
pub(super) struct SinkCounters {
    pub written: AtomicU64,
    pub dropped_queue_full: AtomicU64,
    pub dropped_io: AtomicU64,
    pub throttled: AtomicU64,
    pub rejected_after_shutdown: AtomicU64,
    pub dead: AtomicBool,
}
