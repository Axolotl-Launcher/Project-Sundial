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
    probe_busy: bool,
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
            probe_busy: false,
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
        let primary = ready_primaries(&ranked).next().map(|c| c.url.clone());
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
        let (changed, probe) = engine.capacity_events();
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
            head = Some(engine.queue_asset().await);
        } else {
            tokio::select! {
                ()=changed=>{},
                ()=probe, if set.probe_busy=>{},
                ()=async {tokio::time::sleep(set.reopen.unwrap_or_default()).await}, if set.reopen.is_some()=>{}
            }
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
        let preference = preference(engine, network, &candidate, leader, assets);
        let index = set
            .sources
            .iter()
            .position(|s| s.url == candidate.url)
            .unwrap_or_else(|| {
                set.sources.push(Source::new(candidate.url.into(), set.job));
                set.sources.len() - 1
            });
        let source = &mut set.sources[index];
        let Some(priority) = source.prepare(engine.resources, preference.probing) else {
            continue;
        };
        if !priority.delay.is_zero() {
            set.reopen = Some(set.reopen.map_or(priority.delay, |d| d.min(priority.delay)));
        }
        let full = source
            .host
            .as_ref()
            .is_some_and(|host| engine.host_full(host, network, set.job.purpose));
        let key = (
            priority.delay,
            preference.restricted,
            full,
            preference.defer,
            priority.used,
            candidate.tier,
        );
        if best.as_ref().is_none_or(|(current, _, _)| key < *current) {
            set.probe_busy = preference.probing && preference.restricted;
            set.blocked = assets && (full || set.probe_busy);
            set.cold = preference.lease;
            best = Some((key, index, priority));
        }
    }
    best.map(|(_, index, priority)| (index, priority))
}
fn ready_primaries(candidates: &[DownloadCandidate]) -> impl Iterator<Item = &DownloadCandidate> {
    candidates
        .iter()
        .filter(|c| c.tier == Tier::Primary && c.gate == Gate::Ready)
}
fn leader(
    engine: &SourceResources<'_>,
    network: &impl Network,
    candidates: &[DownloadCandidate],
) -> Option<axlauncher_network_spi::Estimate> {
    if !engine.can_compare() {
        return None;
    }
    let mut ready = ready_primaries(candidates);
    let first = ready.next()?;
    ready.next()?;
    Some(network.download_estimate(&first.url))
}
#[derive(Default)]
struct Preference {
    restricted: bool,
    defer: bool,
    probing: bool,
    lease: Option<crate::resources::Lease>,
}

fn preference(
    engine: &SourceResources<'_>,
    network: &impl Network,
    candidate: &DownloadCandidate,
    leader: Option<axlauncher_network_spi::Estimate>,
    assets: bool,
) -> Preference {
    let estimate = leader.map(|_| network.download_estimate(&candidate.url));
    // After a cold race a single independent request distinguishes a slow handshake from a dead origin.
    let sample = candidate.role == axlauncher_network_spi::Role::Original
        && estimate.is_some_and(|e| e.cold_loss && !e.unresponsive);
    if candidate.gate == Gate::Probe || assets && sample {
        let lease = engine.reserve_probe(&candidate.url);
        return Preference {
            restricted: lease.is_none(),
            probing: true,
            lease,
            ..Preference::default()
        };
    }
    let Some((first, estimate)) = leader.zip(estimate) else {
        return Preference::default();
    };
    let (cold, lease) = engine.cold_admission(&candidate.url, estimate, candidate.role);
    let lag = crate::profile::lags(estimate, first);
    let throttled = lag && estimate.bytes_per_second.is_some_and(|rate| rate < 32768.);
    Preference {
        restricted: cold || throttled || estimate.cold_loss || !assets && lag,
        defer: lag,
        lease,
        probing: false,
    }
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
