// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod active;
mod cleaner;
mod metrics;
mod scan;

use std::time::Duration;

pub use active::ActiveFiles;
pub use cleaner::{CleanerHandle, CleanerTrigger};
pub(crate) use metrics::LogMetrics;
pub use scan::{SweepReport, sweep_root};

pub const DEFAULT_RETENTION_DAYS: u64 = 7;

pub const DEFAULT_SWEEP_INTERVAL: Duration = Duration::from_secs(30 * 60);

pub const DEFAULT_RECENT_MTIME_GUARD: Duration = Duration::from_secs(10 * 60);

pub const DEFAULT_MAX_ENTRIES_PER_DIR: usize = 1_000;

pub const MIN_SWEEP_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetentionPolicy {
    pub max_age: Option<Duration>,
    pub sweep_interval: Duration,
    pub recent_mtime_guard: Duration,
    pub max_entries_per_dir: usize,
}

impl Default for RetentionPolicy {
    fn default() -> Self {
        Self {
            max_age: Some(Duration::from_secs(DEFAULT_RETENTION_DAYS * 86_400)),
            sweep_interval: DEFAULT_SWEEP_INTERVAL,
            recent_mtime_guard: DEFAULT_RECENT_MTIME_GUARD,
            max_entries_per_dir: DEFAULT_MAX_ENTRIES_PER_DIR,
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/observability/src/cleanup/test_support.rs"]
mod test_support;
