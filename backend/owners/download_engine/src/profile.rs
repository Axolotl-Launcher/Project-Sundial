// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_download_spi::{DEFAULT_CONCURRENCY, DEFAULT_FILE_CONNECTIONS, DownloadPurpose};
use axlauncher_network_spi::{DownloadProtocol, HostKind};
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
        let connections = NonZeroUsize::new(DEFAULT_CONCURRENCY).unwrap_or(NonZeroUsize::MIN);
        Self {
            connections,
            connections_per_host: connections,
            connections_per_file: NonZeroUsize::new(DEFAULT_FILE_CONNECTIONS)
                .unwrap_or(NonZeroUsize::MIN),
            min_split: DEFAULT_MIN_SPLIT,
            buffer_bytes: DEFAULT_BUFFER_BUDGET,
            bytes_per_second: None,
            protocol: DownloadProtocol::default(),
        }
    }
}

impl DownloadPolicy {
    pub(crate) fn host_limit(&self, purpose: DownloadPurpose) -> NonZeroUsize {
        if purpose == DownloadPurpose::GameAsset {
            self.connections_per_host
        } else {
            self.connections_per_host
                .min(NonZeroUsize::new(64).unwrap())
        }
    }
}

pub(crate) struct Profile {
    pub protocol: DownloadProtocol,
    pub parallelism: usize,
    pub min_split: u64,
    pub probe_unknown: bool,
    pub endgame: bool,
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

pub const LARGE: u64 = 8 * 1024 * 1024;
pub fn tiny(size: Option<u64>) -> bool {
    size.is_some_and(|n| n <= 1024 * 1024)
}
impl Profile {
    pub fn for_job(job: crate::DownloadJob<'_>, policy: &DownloadPolicy, host: HostKind) -> Self {
        use DownloadPurpose::*;
        let small = tiny(job.size);
        let large = job.size.is_some_and(|n| n >= LARGE);
        let mcim = host == HostKind::Mcim;
        let width = if small {
            1
        } else if mcim {
            2
        } else if large {
            16
        } else {
            4
        };
        let negotiated = small || !large && host == HostKind::Mojang;
        Self {
            endgame: large && !mcim,
            protocol: if negotiated && policy.protocol == DownloadProtocol::Http1 {
                DownloadProtocol::Automatic
            } else {
                policy.protocol
            },
            parallelism: width.min(policy.connections_per_file.get()),
            min_split: if mcim && large {
                4 * 1024 * 1024
            } else {
                policy.min_split.get()
            },
            probe_unknown: matches!(
                job.purpose,
                LoaderInstaller
                    | ContentFile { batch: false }
                    | PackArchive
                    | Diagnostic { batch: false }
            ),
        }
    }
}

/// Avoid paying a large measured latency penalty merely to bypass a busy host.
pub(crate) fn lags(
    source: axlauncher_network_spi::Estimate,
    leader: axlauncher_network_spi::Estimate,
) -> bool {
    source.unresponsive
        || source.cold_loss
        || matches!((source.ttfb,leader.ttfb),(Some(a),Some(b)) if a>std::time::Duration::from_millis(150) && a>b.saturating_mul(4))
        || matches!((source.bytes_per_second,leader.bytes_per_second),(Some(a),Some(b)) if a<32768. && a*2.<b)
}
