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
        let mut selected = self.next(engine, network)?;
        while !self.sources[selected.0].ready(selected.1, wait).await {
            selected = self.next(engine, network)?;
        }
        Some(selected.0)
    }
    fn next(
        &mut self,
        engine: &SourceResources<'_>,
        network: &impl Network,
    ) -> Option<(usize, SourcePriority)> {
        let items = self.initial.take().unwrap_or_else(|| {
            network.download_candidates(self.job.sources, self.trusted, self.job.size)
        });
        self.select(engine, network, items)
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
fn choose(
    set: &mut Candidates<'_>,
    engine: &SourceResources<'_>,
    network: &impl Network,
    candidates: Vec<DownloadCandidate>,
) -> Option<(usize, SourcePriority)> {
    let mut best = None;
    let compare = !engine.resources.limited()
        && candidates
            .iter()
            .filter(|c| c.tier == Tier::Primary && c.gate == Gate::Ready)
            .count()
            > 1;
    let leader = compare.then(|| network.download_estimate(&candidates[0].url));
    for candidate in candidates {
        if engine.excluded(&candidate.url)
            || engine.remaining(&candidate.url) == 0
            || matches!(candidate.gate, Gate::Open(_))
            || candidate.tier == Tier::Fallback && !set.fallback
        {
            continue;
        }
        let index = set
            .sources
            .iter()
            .position(|s| s.url == candidate.url)
            .unwrap_or_else(|| {
                set.sources.push(Source::new(candidate.url.into(), set.job));
                set.sources.len() - 1
            });
        let source = &set.sources[index];
        let Some(priority) = source.priority(engine.resources) else {
            continue;
        };
        let full = source
            .host
            .as_ref()
            .is_some_and(|host| engine.host_full(host, network));
        let (defer, lease) = if let Some(first) = leader {
            cold_admission(engine, network, &source.url, first, candidate.role)
        } else {
            (false, None)
        };
        let key = (priority.delay, defer, full, priority.used, candidate.tier);
        if best.as_ref().is_none_or(|(current, _, _)| key < *current) {
            set.cold = lease;
            best = Some((key, index, priority));
        }
    }
    best.map(|(_, index, priority)| (index, priority))
}
// Bound unmeasured primary admissions before staging so a cold batch leaves room for the alternate.
fn cold_admission(
    engine: &SourceResources<'_>,
    network: &impl Network,
    url: &str,
    first: axlauncher_network_spi::Estimate,
    role: axlauncher_network_spi::Role,
) -> (bool, Option<crate::resources::Lease>) {
    let estimate = network.download_estimate(url);
    if crate::profile::lags(estimate, first) {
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
    let window = engine.resources.connection_usage().2;
    let width = std::num::NonZeroUsize::new((window / 2).clamp(1, 4)).unwrap();
    let lease = engine
        .resources
        .cold_hosts
        .for_key(parsed.origin().ascii_serialization(), width)
        .try_lease();
    (lease.is_none(), lease)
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
