// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::DownloadPolicy;
use crate::{
    DownloadJob,
    connections::Lane,
    resources::Quotas,
    transfer::TransferResources,
    weighted::{FileShare, WeightedConnections},
};
use axlauncher_network_spi::Network;

/// Grace period for a cold connection race.
const COLD_RACE_GRACE: std::time::Duration = std::time::Duration::from_secs(2);

pub(super) struct SourceResources<'a> {
    resume: crate::resume::Resume,
    budget: crate::transfer::Budget,
    pub(super) policy: &'a DownloadPolicy,
    pub(super) resources: &'a TransferResources,
    hosts: &'a Quotas<String>,
    connection_shares: &'a [WeightedConnections; 3],
    storage: Option<&'a axlauncher_storage::DataDir>,
}

impl<'a> SourceResources<'a> {
    pub(super) fn profile(
        &self,
        job: DownloadJob<'_>,
        route: axlauncher_network_spi::DownloadHost,
        origin: &url::Origin,
        verified: bool,
    ) -> crate::profile::Profile {
        let mut profile = crate::profile::Profile::for_job(job, self.policy, route.kind);
        let host = self.policy.host_limit(job.purpose).min(route.limit).get();
        let (_, configured, _) = self.resources.connection_usage();
        let ceiling = self.resources.capped_window(origin);
        let limit = configured.min(ceiling.unwrap_or(configured));
        profile.parallelism = profile.parallelism.min(host).min(limit);
        profile.parallel_start &= verified && ceiling.is_none();
        if !profile.parallel_start && job.size.is_some_and(|size| size < crate::profile::LARGE) {
            profile.parallelism = profile.parallelism.min(4);
        }
        profile.endgame |= profile.parallel_start && profile.parallelism >= 8;
        if host >= 64 && (profile.parallelism > 32 || crate::profile::batch(job.purpose)) {
            self.resources.connections.begin_assets();
        }
        profile
    }

    pub(super) fn begin_rescue(&self) {
        self.budget.begin_rescue();
    }
    pub(super) fn remaining(&self, url: &str) -> usize {
        self.budget.remaining(url)
    }
    pub(super) fn excluded(&self, url: &str) -> bool {
        self.budget.excluded(url)
    }
    pub(super) fn whole_only(&self, url: &str) -> bool {
        self.budget.whole_only(url)
    }
    pub(super) fn isolate(&self, url: &str) -> bool {
        self.budget.isolate(url)
    }
    pub(super) async fn flush(&self) -> std::io::Result<()> {
        self.resume.flush().await
    }
    pub(super) async fn resume_file(
        &self,
        strategy: &crate::ranges::FileTransfer<'_, '_, impl Network>,
        check: Option<&crate::verify::Verification>,
        mode: &mut crate::ranges::TransferMode,
        wait: &mut crate::retry::WaitBudget,
    ) -> Result<Option<crate::stage::Staged>, crate::transfer::TransferError> {
        use crate::ranges::TransferMode;
        let Some(data) = self.storage else {
            return Ok(None);
        };
        if matches!(mode, TransferMode::Whole | TransferMode::Paused(_)) {
            return Ok(None);
        }
        strategy
            .persistent(data, &self.resume, check, mode, wait)
            .await
    }
    pub(super) async fn race_connections<'u, Net: Network>(
        &self,
        job: DownloadJob<'_>,
        urls: impl Iterator<Item = &'u str>,
        network: &Net,
    ) -> Option<&'u str> {
        use futures::{StreamExt, stream::FuturesUnordered};
        let (active, _, window) = self.resources.connection_usage();
        if window.saturating_sub(active) < 2 {
            return None;
        }
        let mut origins = std::collections::HashSet::new();
        let pending: FuturesUnordered<_> = urls
            .filter_map(|url| {
                let parsed = url::Url::parse(url).ok()?;
                (parsed.scheme() == "https" && origins.insert(parsed.origin())).then_some(url)
            })
            .take(window - active)
            .zip(std::iter::from_fn(Net::TRY_COLD_RACE))
            .map(|(url, permit)| async move {
                let _permit = permit;
                self.preconnect(job, url, network).await.then_some(url)
            })
            .collect();
        if pending.len() < 2 {
            return None;
        }
        let mut connected = pending.filter_map(std::future::ready);
        tokio::select! {
            biased;
            winner = connected.next() => winner,
            () = async { tokio::time::sleep(COLD_RACE_GRACE).await } => None,
        }
    }
    pub(super) async fn preconnect(
        &self,
        job: DownloadJob<'_>,
        primary: &str,
        network: &impl Network,
    ) -> bool {
        use futures::FutureExt;
        if self.resources.limited() || self.resources.connections.usage().2 < 2 {
            return false;
        }
        let Ok(url) = url::Url::parse(primary) else {
            return false;
        };
        let Some(key) = url.host_str() else {
            return false;
        };
        if self
            .resources
            .cooldown(&url.origin(), std::time::Duration::ZERO)
            .is_some()
        {
            return false;
        }
        let host = self.host(key, network, job.purpose);
        let Some(_host) = host.try_lease() else {
            return false;
        };
        let lane = crate::connections::Lane::for_purpose(job.purpose);
        let Some(_global) = self.resources.connections.acquire(lane).now_or_never() else {
            return false;
        };
        let profile =
            crate::profile::Profile::for_job(job, self.policy, network.download_host(key).kind);
        network.preconnect(primary, profile.protocol).await
    }
    pub(super) fn host(
        &self,
        host: &str,
        network: &impl Network,
        purpose: axlauncher_download_spi::DownloadPurpose,
    ) -> crate::resources::Quota {
        let limit = self
            .policy
            .host_limit(purpose)
            .min(network.download_host(host).limit);
        self.hosts.for_key(host.to_owned(), limit)
    }
    pub(super) fn capacity_events(
        &self,
    ) -> (impl Future<Output = ()> + '_, impl Future<Output = ()> + '_) {
        (
            self.hosts.capacity_changed(),
            self.resources.probes.capacity_changed(),
        )
    }
    pub(super) async fn queue_asset(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.resources.asset_queue.lock().await
    }
    pub(super) fn reserve_probe(&self, url: &str) -> Option<crate::resources::Lease> {
        let origin = url::Url::parse(url).ok()?.origin().ascii_serialization();
        self.resources
            .probes
            .for_key(origin, std::num::NonZeroUsize::MIN)
            .try_lease()
    }
    pub(super) fn can_compare(&self) -> bool {
        !self.resources.limited()
    }
    // Bound unmeasured primary admissions before staging so a cold batch leaves room for the alternate.
    pub(super) fn cold_admission(
        &self,
        url: &str,
        estimate: axlauncher_network_spi::Estimate,
        role: axlauncher_network_spi::Role,
    ) -> (bool, Option<crate::resources::Lease>) {
        if estimate.unresponsive {
            return (true, None);
        }
        if !estimate.empirical
            || estimate.ttfb.is_some()
            || role == axlauncher_network_spi::Role::Mirror
        {
            return (false, None);
        }
        let Ok(parsed) = url::Url::parse(url) else {
            return (true, None);
        };
        let window = self.resources.connection_usage().2;
        let width =
            std::num::NonZeroUsize::new((window / 2).min(4)).unwrap_or(std::num::NonZeroUsize::MIN);
        let lease = self
            .resources
            .cold_hosts
            .for_key(parsed.origin().ascii_serialization(), width)
            .try_lease();
        (lease.is_none(), lease)
    }
    pub(super) fn host_full(
        &self,
        host: &str,
        network: &impl Network,
        purpose: axlauncher_download_spi::DownloadPurpose,
    ) -> bool {
        self.host(host, network, purpose).full()
    }
    pub(super) fn plan(
        &self,
        job: DownloadJob<'a>,
        lane: Lane,
        trusted: bool,
        endgame: bool,
    ) -> crate::transfer::Plan<'_> {
        self.budget.start_attempt();
        crate::transfer::Plan {
            job,
            trusted,
            endgame,
            hosts: self.hosts,
            limit: self.policy.host_limit(job.purpose),
            shares: &self.connection_shares[lane as usize],
            budget: &self.budget,
        }
    }
    pub(super) fn register(&self, job: DownloadJob<'_>, width: usize) -> FileShare<'a> {
        self.connection_shares[Lane::for_purpose(job.purpose) as usize].register(job.size, width)
    }
    pub(super) fn new(
        policy: &'a DownloadPolicy,
        resources: &'a TransferResources,
        hosts: &'a Quotas<String>,
        connection_shares: &'a [WeightedConnections; 3],
        storage: Option<&'a axlauncher_storage::DataDir>,
    ) -> Self {
        Self {
            resume: crate::resume::Resume::default(),
            budget: crate::transfer::Budget::default(),
            policy,
            resources,
            hosts,
            connection_shares,
            storage,
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/download_engine/src/engine/admission.rs"]
mod tests;
