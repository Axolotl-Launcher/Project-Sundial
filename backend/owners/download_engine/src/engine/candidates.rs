// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Source, SourcePriority, SourceResources};
use crate::stage::Staged;
use crate::verify::Verification;
use crate::{DownloadJob, retry::WaitBudget, transfer::TransferError};
use axlauncher_download_spi::DownloadFailure;
use axlauncher_network_spi::{
    DownloadCandidate, FetchError, Gate, Network, Tier, TransportFailure,
};
use std::sync::{Arc, atomic::AtomicU64};

pub(super) struct Candidates<'a> {
    sources: Vec<Source<'a>>,
    job: DownloadJob<'a>,
    trusted: bool,
    fallback: bool,
    blocked: bool,
    reopen: Option<std::time::Duration>,
    cold: Option<crate::resources::Lease>,
    initial: Option<Vec<DownloadCandidate>>,
}
impl<'a> Candidates<'a> {
    pub(super) fn new(job: DownloadJob<'a>, trusted: bool) -> Self {
        Self {
            sources: Vec::new(),
            job,
            trusted,
            fallback: false,
            blocked: false,
            reopen: None,
            cold: None,
            initial: None,
        }
    }
    pub(super) async fn run<Net: Network>(
        &mut self,
        resources: &SourceResources<'_>,
        network: &Net,
        verify: Option<&Verification>,
        written: &Arc<AtomicU64>,
        lane: &crate::engine::rescue::LaneFiles,
    ) -> Result<Staged, DownloadFailure> {
        let active = lane.enter();
        let job = self.job;
        let ranked = network.download_candidates(job.sources, self.trusted, job.size);
        let primary = ranked
            .iter()
            .find(|c| c.tier == Tier::Primary && c.gate == Gate::Ready)
            .map(|c| c.url.clone());
        self.initial = Some(ranked);
        let warm = resources.preconnect(job, primary, network);
        let mut round = Box::pin(self.round(resources, network, verify, written));
        let first =
            tokio::select! {biased; result=&mut round=>result, ()=warm=>round.as_mut().await};
        drop(round);
        if !self.rescuable(&first) {
            return first;
        }
        drop(active);
        lane.park().await;
        let _active = lane.enter();
        (Net::DOWNLOAD_EVENT)(network, axlauncher_network_spi::DownloadEvent::Rescue);
        resources.begin_rescue();
        self.sources.iter_mut().for_each(Source::restart);
        let result = self.round(resources, network, verify, written).await;
        if self.rescuable(&result) {
            return result.map_err(|e| DownloadFailure::Unavailable(e.to_string()));
        }
        result
    }
    fn rescuable(&self, result: &Result<Staged, DownloadFailure>) -> bool {
        result.is_err()
            && !self.sources.is_empty()
            && self.sources.iter().any(|s| s.failure_rank().is_some())
            && self.sources.iter().all(Source::transient)
    }
    async fn round(
        &mut self,
        resources: &SourceResources<'_>,
        network: &impl Network,
        verify: Option<&Verification>,
        written: &Arc<AtomicU64>,
    ) -> Result<Staged, DownloadFailure> {
        let job = self.job;
        let mut wait = WaitBudget::default();
        while let Some(index) = self.ready(resources, network, &mut wait).await {
            let error = match self.sources[index]
                .attempt(resources, network, job, verify, &mut wait, written)
                .await
            {
                Ok(staging) => return Ok(staging),
                Err(error @ TransferError::Disk(_)) => return Err(self.disk_failure(index, error)),
                Err(error) => error,
            };
            self.cold = None;
            self.failed(index, error);
        }
        Err(super::source::source_failure(&self.sources, job.sources))
    }
    fn disk_failure(&mut self, index: usize, error: TransferError) -> DownloadFailure {
        let message = error.to_string();
        self.failed(index, error);
        message.into()
    }
    fn failed(&mut self, index: usize, error: TransferError) {
        self.fallback |= transient(&error);
        self.sources[index].failed(error);
    }
    pub(super) async fn ready(
        &mut self,
        engine: &SourceResources<'_>,
        network: &impl Network,
        wait: &mut WaitBudget,
    ) -> Option<usize> {
        let mut selected = wait_for_capacity(self, engine, network).await?;
        while !self.sources[selected.0].ready(selected.1, wait).await {
            self.cold = None;
            selected = wait_for_capacity(self, engine, network).await?;
        }
        Some(selected.0)
    }
    fn select(
        &mut self,
        engine: &SourceResources<'_>,
        network: &impl Network,
        candidates: Vec<DownloadCandidate>,
    ) -> Option<(usize, SourcePriority)> {
        choose(self, engine, network, candidates)
    }
}
async fn wait_for_capacity(
    set: &mut Candidates<'_>,
    engine: &SourceResources<'_>,
    network: &impl Network,
) -> Option<(usize, SourcePriority)> {
    let mut head = None;
    loop {
        let changed = engine.hosts.capacity_changed();
        let items = set.initial.take().unwrap_or_else(|| {
            network.download_candidates(set.job.sources, set.trusted, set.job.size)
        });
        let (index, priority) = set.select(engine, network, items)?;
        if !set.blocked || !priority.delay.is_zero() {
            return Some((index, priority));
        }
        // Only the FIFO head watches capacity and the earliest circuit deadline.
        set.cold = None;
        if head.is_none() {
            head = Some(engine.resources.asset_queue.lock().await);
        } else if let Some(delay) = set.reopen {
            tokio::select! { () = changed => {}, () = tokio::time::sleep(delay) => {} }
        } else {
            changed.await;
        }
    }
}
fn choose(
    set: &mut Candidates<'_>,
    engine: &SourceResources<'_>,
    network: &impl Network,
    candidates: Vec<DownloadCandidate>,
) -> Option<(usize, SourcePriority)> {
    let mut best = None;
    let assets = set.job.purpose == axlauncher_download_spi::DownloadPurpose::GameAsset
        && candidates.len() > 1;
    set.reopen = candidates
        .iter()
        .filter_map(|c| match c.gate {
            Gate::Open(d) => Some(d),
            _ => None,
        })
        .min();
    let leader = leader(engine, network, &candidates);
    for candidate in candidates {
        if engine.excluded(&candidate.url)
            || engine.remaining(&candidate.url) == 0
            || matches!(candidate.gate, Gate::Open(_))
            || candidate.tier == Tier::Fallback && !set.fallback
        {
            continue;
        }
        let probing = candidate.gate == Gate::Probe && assets;
        let (restricted, defer, lease) =
            preference(engine, network, &candidate, leader, probing, assets)?;
        let index = set
            .sources
            .iter()
            .position(|s| s.url == candidate.url)
            .unwrap_or_else(|| {
                set.sources.push(Source::new(candidate.url.into(), set.job));
                set.sources.len() - 1
            });
        let source = &mut set.sources[index];
        source.probing = probing;
        let Some(priority) = source.priority(engine.resources) else {
            continue;
        };
        if !priority.delay.is_zero() {
            set.reopen = Some(set.reopen.map_or(priority.delay, |d| d.min(priority.delay)));
        }
        let full = source
            .host
            .as_ref()
            .is_some_and(|host| engine.host_full(host, network));
        let key = (
            priority.delay,
            restricted,
            full,
            defer,
            priority.used,
            candidate.tier,
        );
        if best.as_ref().is_none_or(|(current, _, _)| key < *current) {
            set.blocked = assets && full;
            set.cold = lease;
            best = Some((key, index, priority));
        }
    }
    best.map(|(_, index, priority)| (index, priority))
}
fn leader(
    engine: &SourceResources<'_>,
    network: &impl Network,
    candidates: &[DownloadCandidate],
) -> Option<axlauncher_network_spi::Estimate> {
    let compare = engine.can_compare()
        && candidates
            .iter()
            .filter(|c| c.tier == Tier::Primary && c.gate == Gate::Ready)
            .count()
            > 1;
    compare.then(|| network.download_estimate(&candidates[0].url))
}
fn preference(
    engine: &SourceResources<'_>,
    network: &impl Network,
    candidate: &DownloadCandidate,
    leader: Option<axlauncher_network_spi::Estimate>,
    probing: bool,
    assets: bool,
) -> Option<(bool, bool, Option<crate::resources::Lease>)> {
    Some(if probing {
        let key = url::Url::parse(&candidate.url)
            .ok()?
            .origin()
            .ascii_serialization();
        let probe = engine
            .resources
            .probes
            .for_key(key, std::num::NonZeroUsize::MIN)
            .try_lease();
        (probe.is_none(), false, probe)
    } else if let Some(first) = leader {
        let estimate = network.download_estimate(&candidate.url);
        let (cold, lease) = engine.cold_admission(&candidate.url, estimate, candidate.role);
        let lag = crate::profile::lags(estimate, first);
        let throttled = lag && estimate.bytes_per_second.is_some_and(|rate| rate < 32768.);
        (cold || throttled || !assets && lag, lag, lease)
    } else {
        (false, false, None)
    })
}
fn transient(error: &TransferError) -> bool {
    match error {
        TransferError::RangeRecoveryExhausted(e) | TransferError::RangeWaitExceeded(e) => {
            transient(e)
        }
        TransferError::Open(e) | TransferError::Body(e) => matches!(
            e,
            FetchError::Transport {
                kind: TransportFailure::Dns
                    | TransportFailure::Connect
                    | TransportFailure::Tls
                    | TransportFailure::Reset
                    | TransportFailure::Timeout(_),
                ..
            } | FetchError::HttpRetryable {
                status: 500..=599,
                ..
            } | FetchError::Rejected {
                status: 500..=599,
                ..
            }
        ),
        _ => false,
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/download_engine/src/engine/candidates.rs"]
mod tests;
