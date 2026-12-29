// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Concurrent file downloads with digest verification and atomic writes.

use std::future::pending;

use axlauncher_download_spi::{DownloadFailure, ExtraDigest, FileDownloader};
use axlauncher_network_spi::Network;

mod blocking;
mod connections;
mod engine;
mod hedge;
mod profile;
mod ranges;
mod resources;
mod resume;
mod retry;
mod stage;
mod transfer;
mod verify;
mod watch;
mod weighted;

pub use axlauncher_download_spi::{DEFAULT_CONCURRENCY, DownloadJob, TransferStats};
pub use axlauncher_network_spi::DownloadProtocol;
pub use engine::{DownloadEngine, DownloadPolicy, DownloadWorkers};
/// Named numeric constants of the download protocol, re-exported once so the
/// protocol document and the unit tests read from a single list.
#[cfg(test)]
mod protocol {
    pub(crate) use crate::connections::window::{
        ASSET_FLOOR, ASSET_TINY_INTERVAL, BATCH_EXPAND_DIVISOR, BUSY_DENOMINATOR, BUSY_NUMERATOR,
        EVALUATION_INTERVAL, FAILURE_DIVISOR, FAILURE_MIN, FREEZE_BYTES_PER_SLOT, FREEZE_MAX,
        FREEZE_MIN, GROWTH_DIVISOR, GROWTH_MIN_STEP, GROWTH_THRESHOLD, REVERT_HOLD,
        REVERT_THRESHOLD, SHRINK_DENOMINATOR, SHRINK_FLOOR, SHRINK_HOLD, SHRINK_NUMERATOR,
        TINY_COMPLETION_THRESHOLD, TINY_SHARE_FACTOR, WINDOW_INITIAL,
    };
    pub(crate) use crate::profile::{
        DEFAULT_BUFFER_BUDGET, DEFAULT_MIN_SPLIT, LARGE, MEDIUM, QUICK_OPEN,
    };
    pub(crate) use crate::ranges::RANGE_THRESHOLD;
    pub(crate) use crate::ranges::ramp::{INITIAL, SAMPLE, TRIAL};
    pub(crate) use crate::ranges::segments::{MIN_PEERS, SEGMENT_TIME};
    pub(crate) use crate::ranges::startup::delayed::INTERVAL;
    pub(crate) use crate::ranges::startup::{BURST, FOURTH_SAMPLE, GROUP, KIB, PAIR_MIN, QUICK};
    pub(crate) use crate::resources::BUFFER_BYTES;
    pub(crate) use crate::resume::{CHECKPOINT_BYTES, CHECKPOINT_TIME};
    pub(crate) use crate::retry::{COOLDOWN_JITTER_MS, FIRST_BACKOFF_MS, RECOVERIES, WAIT_LIMIT};
    pub(crate) use crate::transfer::opening::{
        FIRST, HANDSHAKES, INITIAL_HANDSHAKES, PROBES, SECOND,
    };
    pub(crate) use crate::watch::{MIN_SAMPLES, TICK, WINDOW};
}

// Cargo Shear scans imports inside the crate but misses the mirrored tests.
#[cfg(test)]
use tempfile as test_tempfile;

/// In-process connection of a transfer engine and a network provider.
pub struct Direct<'a, Transport>(pub &'a Transport);

impl<Transport: Network> FileDownloader for Direct<'_, Transport> {
    async fn download(
        &self,
        job: DownloadJob<'_>,
        digest: Option<ExtraDigest>,
    ) -> Result<(), DownloadFailure> {
        DownloadEngine::shared()
            .download_cancellable(
                self.0,
                job,
                digest,
                pending(),
                || true,
                &std::sync::Arc::default(),
            )
            .await
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/lib.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/streaming.rs"]
mod streaming;

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/lib/retry_tests.rs"]
mod retry_tests;

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/lib/range_identity.rs"]
mod range_identity;

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/lib/range_recovery.rs"]
mod range_recovery;

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/lib/range_splitting.rs"]
mod range_splitting;

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/resume_scenarios.rs"]
mod resume_scenarios;

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/lib/assets.rs"]
mod assets;

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/lib/asset_ranges.rs"]
mod asset_ranges;

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/protocol.rs"]
mod protocol_tests;
