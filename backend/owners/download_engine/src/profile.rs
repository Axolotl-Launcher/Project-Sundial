// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_download_spi::{DEFAULT_CONCURRENCY, DEFAULT_FILE_CONNECTIONS, DownloadPurpose};
use axlauncher_network_spi::DownloadProtocol;
use std::num::{NonZeroU64, NonZeroUsize};

const DEFAULT_BUFFER_BUDGET: NonZeroUsize = NonZeroUsize::new(16 * 1024 * 1024).unwrap();
const DEFAULT_MIN_SPLIT: NonZeroU64 = NonZeroU64::new(512 * 1024).unwrap();

/// Limits and per-purpose parameters shared by this engine.
#[derive(Debug, Clone, Copy)]
pub struct DownloadPolicy {
    pub connections: NonZeroUsize,
    pub connections_per_host: NonZeroUsize,
    pub connections_per_file: NonZeroUsize,
    pub min_split: NonZeroU64,
    pub buffer_bytes: NonZeroUsize,
    pub bytes_per_second: Option<NonZeroU64>,
    pub protocol: DownloadProtocol,
}
impl Default for DownloadPolicy {
    fn default() -> Self {
        Self {
            connections: NonZeroUsize::new(DEFAULT_CONCURRENCY).unwrap(),
            connections_per_host: NonZeroUsize::MAX,
            connections_per_file: NonZeroUsize::new(DEFAULT_FILE_CONNECTIONS).unwrap(),
            min_split: DEFAULT_MIN_SPLIT,
            buffer_bytes: DEFAULT_BUFFER_BUDGET,
            bytes_per_second: None,
            protocol: DownloadProtocol::default(),
        }
    }
}

pub(crate) struct Profile {
    pub protocol: DownloadProtocol,
    pub parallelism: usize,
    pub min_split: u64,
    pub probe_unknown: bool,
}

pub fn rate_group(purpose: DownloadPurpose) -> usize {
    use DownloadPurpose::*;
    match purpose {
        LoaderInstaller
        | ContentFile { batch: false }
        | PackArchive
        | Diagnostic { batch: false } => 0,
        GameFile | JavaRuntime | ContentFile { batch: true } | Diagnostic { batch: true } => 1,
        GameAsset => 2,
        PackFile => 3,
    }
}

impl Profile {
    pub fn for_job(purpose: DownloadPurpose, policy: &DownloadPolicy) -> Self {
        use DownloadPurpose::*;
        Self {
            protocol: if purpose == GameAsset {
                DownloadProtocol::Automatic
            } else {
                policy.protocol
            },
            parallelism: policy.connections_per_file.get(),
            min_split: policy.min_split.get(),
            probe_unknown: matches!(
                purpose,
                LoaderInstaller
                    | ContentFile { batch: false }
                    | PackArchive
                    | Diagnostic { batch: false }
            ),
        }
    }
}
