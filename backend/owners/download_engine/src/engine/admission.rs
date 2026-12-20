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
    pub(super) async fn preconnect(
        &self,
        job: DownloadJob<'_>,
        primary: Option<String>,
        network: &impl Network,
    ) {
        use futures::FutureExt;
        if self.resources.limited() || self.resources.connections.usage().2 < 2 {
            return;
        }
        let Some(primary) = primary else { return };
        let Ok(url) = url::Url::parse(&primary) else {
            return;
        };
        let Some(key) = url.host_str() else { return };
        if self
            .resources
            .cooldown(&url.origin(), std::time::Duration::ZERO)
            .is_some()
        {
            return;
        }
        let host = self.host(key, network, job.purpose);
        let Some(_host) = host.try_lease() else {
            return;
        };
        let lane = crate::connections::Lane::for_purpose(job.purpose);
        let Some(_global) = self.resources.connections.acquire(lane).now_or_never() else {
            return;
        };
        let profile =
            crate::profile::Profile::for_job(job, self.policy, network.download_host(key).kind);
        network.preconnect(&primary, profile.protocol).await;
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
