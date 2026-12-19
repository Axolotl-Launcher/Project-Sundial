// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Transfer measurements shared by the transport and scheduler.
use axlauncher_observability::{Metrics, metric};
use std::hash::{BuildHasher, RandomState};
use std::sync::LazyLock;
use std::time::Duration;
use url::Url;

pub(super) fn headers(url: &str, duration: Duration) {
    static HASH: LazyLock<RandomState> = LazyLock::new(RandomState::new);
    if let Ok(url) = Url::parse(url) {
        Metrics::global().download_ttfb(HASH.hash_one(url.origin()), duration);
    }
}

pub(super) fn record(event: axlauncher_network_spi::DownloadEvent) {
    use axlauncher_network_spi::DownloadEvent;
    let counter = match event {
        DownloadEvent::HedgeStarted => metric::DOWNLOAD_HEDGES,
        DownloadEvent::HedgeWon => metric::DOWNLOAD_HEDGES_WON,
        DownloadEvent::Rescue => metric::DOWNLOAD_RESCUES,
    };
    Metrics::global().counter(counter).inc();
}

pub fn tail(duration: Duration) {
    Metrics::global()
        .histogram(metric::DOWNLOAD_TAIL)
        .observe(duration);
}

pub fn counts() -> (u64, u64, u64) {
    let metrics = Metrics::global();
    (
        metrics.counter(metric::DOWNLOAD_HEDGES).get(),
        metrics.counter(metric::DOWNLOAD_HEDGES_WON).get(),
        metrics.counter(metric::DOWNLOAD_RESCUES).get(),
    )
}
