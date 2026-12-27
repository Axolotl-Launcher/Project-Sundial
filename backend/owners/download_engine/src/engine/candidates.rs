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
        let primary = self.initial_order(resources, network).await;
        // A single-stream GET can use the first multiplexed shard directly.
        // A HEAD on that shard would serialize it behind another round trip.
        let warm = futures::future::OptionFuture::from(
            primary
                .as_deref()
                .filter(|_| !crate::profile::tiny(job.size))
                .map(|url| resources.preconnect(job, url, network)),
        );
        let mut round = Box::pin(self.round(resources, network, verify, written));
        let first =
            tokio::select! {biased; result=&mut round=>result, _=warm=>round.as_mut().await};
        drop(round);
        if !self.rescuable(&first) {
            return first;
        }
        drop(active);
        lane.park().await;
        let _active = lane.enter();
        (Net::DOWNLOAD_EVENT)(network, axlauncher_network_spi::DownloadEvent::Rescue);
        resources.begin_rescue();
        self.sources
            .iter_mut()
            .filter(|s| s.transient())
            .for_each(Source::restart);
        let result = self.round(resources, network, verify, written).await;
        if self.rescuable(&result) {
            return result.map_err(|e| DownloadFailure::Unavailable(e.to_string()));
        }
        result
    }
    async fn initial_order(
        &mut self,
        engine: &SourceResources<'_>,
        network: &impl Network,
    ) -> Option<String> {
        let job = self.job;
        let ranked = network.download_candidates(job.sources, self.trusted, job.size);
        if !engine.can_compare() || !cold_start(network, &ranked, job.size) {
            let primary = ready_primaries(&ranked).next().map(|c| c.url.clone());
            self.initial = Some(ranked);
            return primary;
        }
        let urls = ready_primaries(&ranked).map(|c| c.url.as_str());
        let winner = engine.race_connections(job, urls, network).await?;
        // A different transfer may have opened a circuit or established a rate while we waited.
        let mut current = network.download_candidates(job.sources, self.trusted, job.size);
        if engine.can_compare()
            && cold_start(network, &current, job.size)
            && let Some(index) = current
                .iter()
                .position(|c| c.url == winner && ready_primary(c))
        {
            current[..=index].rotate_right(1);
        }
        self.initial = Some(current);
        None
    }
    fn rescuable(&self, result: &Result<Staged, DownloadFailure>) -> bool {
        // A missing replica must not stop another CDN from resuming a pack file.
        let pack = self.job.purpose == axlauncher_download_spi::DownloadPurpose::PackFile;
        result.is_err()
            && self
                .sources
                .iter()
                .any(|s| s.transient() && s.failure_rank().is_some())
            && self
                .sources
                .iter()
                .all(|s| s.transient() || pack && matches!(s.rejection(), Some(403 | 404)))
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
        if job.purpose == axlauncher_download_spi::DownloadPurpose::PackFile
            && self.reopen.is_some()
            && self
                .sources
                .iter()
                .all(|s| s.failure_rank().is_none() || matches!(s.rejection(), Some(403 | 404)))
        {
            return Err(DownloadFailure::Unavailable(
                "A download source is temporarily suspended.".into(),
            ));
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
    set.reopen = None;
    let compare = engine.can_compare() && ready_primaries(&candidates).nth(1).is_some();
    for candidate in candidates {
        if engine.excluded(&candidate.url)
            || engine.remaining(&candidate.url) == 0
            || candidate.tier == Tier::Fallback && !set.fallback
        {
            continue;
        }
        if let Gate::Open(delay) = candidate.gate {
            set.reopen = Some(set.reopen.map_or(delay, |d| d.min(delay)));
            continue;
        }
        let preference = preference(engine, network, &candidate, compare, assets);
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
    candidates.iter().filter(|c| ready_primary(c))
}
fn ready_primary(candidate: &DownloadCandidate) -> bool {
    candidate.tier == Tier::Primary && candidate.gate == Gate::Ready
}
fn cold_start(network: &impl Network, candidates: &[DownloadCandidate], size: Option<u64>) -> bool {
    let mut ready = ready_primaries(candidates);
    // Keep explicit mirror preference and circuit probes ahead of speculative work.
    ready
        .next()
        .is_some_and(|c| c.role == axlauncher_network_spi::Role::Original)
        && ready.next().is_some()
        && !candidates.iter().any(|c| c.gate == Gate::Probe)
        && ready_primaries(candidates).all(|c| {
            let estimate = network.download_estimate(&c.url);
            estimate.bytes_per_second.is_none()
                && (!crate::profile::tiny(size) || estimate.ttfb.is_none())
        })
}
#[derive(Default)]
struct Preference {
    restricted: bool,
    probing: bool,
    lease: Option<crate::resources::Lease>,
}

fn preference(
    engine: &SourceResources<'_>,
    network: &impl Network,
    candidate: &DownloadCandidate,
    compare: bool,
    assets: bool,
) -> Preference {
    let estimate = compare.then(|| network.download_estimate(&candidate.url));
    // After a cold race a single independent request distinguishes a slow handshake from a dead origin.
    let sample = candidate.role == axlauncher_network_spi::Role::Original
        && estimate.is_some_and(|e| e.cold_loss && !e.unresponsive);
    if candidate.gate == Gate::Probe || assets && sample {
        let lease = engine.reserve_probe(&candidate.url);
        return Preference {
            restricted: lease.is_none(),
            probing: true,
            lease,
        };
    }
    let Some(estimate) = estimate else {
        return Preference::default();
    };
    let (cold, lease) = engine.cold_admission(&candidate.url, estimate, candidate.role);
    Preference {
        restricted: cold || estimate.cold_loss,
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
