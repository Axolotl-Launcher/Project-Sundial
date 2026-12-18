// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Source, SourcePriority, SourceResources};
use crate::{DownloadJob, retry::WaitBudget, transfer::TransferError};
use axlauncher_network_spi::{
    DownloadCandidate, FetchError, Gate, Network, Tier, TransportFailure,
};

pub(super) struct Candidates<'a> {
    sources: Vec<Source<'a>>,
    job: DownloadJob<'a>,
    trusted: bool,
    fallback: bool,
}
impl<'a> Candidates<'a> {
    pub(super) fn new(job: DownloadJob<'a>, trusted: bool) -> Self {
        Self {
            sources: Vec::new(),
            job,
            trusted,
            fallback: false,
        }
    }
    pub(super) async fn run(
        &mut self,
        resources: &SourceResources<'_>,
        network: &impl Network,
        verify: Option<&crate::verify::Verification>,
        written: &std::sync::Arc<std::sync::atomic::AtomicU64>,
    ) -> Result<axlauncher_storage::AtomicFile, axlauncher_download_spi::DownloadFailure> {
        let job = self.job;
        let mut wait = WaitBudget::default();
        while let Some(index) = self.ready(resources, network, &mut wait).await {
            let error = match self.sources[index]
                .attempt(resources, network, job, verify, &mut wait, written)
                .await
            {
                Ok(staging) => return Ok(staging),
                Err(error @ TransferError::Disk(_)) => return Err(error.to_string().into()),
                Err(error) => error,
            };
            self.failed(index, error);
        }
        Err(super::source::source_failure(&self.sources, job.sources))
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
        self.select(
            engine,
            network,
            network.download_candidates(self.job.sources, self.trusted, self.job.size),
        )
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
    for candidate in candidates {
        if matches!(candidate.gate, Gate::Open(_))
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
        let full = source.host.as_ref().is_some_and(|host| {
            let limit = engine
                .policy
                .connections_per_host
                .min(network.download_connection_limit(host));
            engine.hosts.for_key(host.clone(), limit).full()
        });
        let key = (priority.delay, full, priority.used, candidate.tier);
        if best.as_ref().is_none_or(|(current, _, _)| key < *current) {
            best = Some((key, index, priority));
        }
    }
    best.map(|(_, index, priority)| (index, priority))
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
