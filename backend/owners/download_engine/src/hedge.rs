// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Whole files race one backup. Independent, verified ranges share a bounded rescue budget.
mod range;
pub(crate) mod slow;

use crate::{
    resources::{Lease, Quota},
    retry::Attempts,
    stage::Stage,
    transfer::{SmallAsset, Transfer, TransferError},
    verify::{Verification, verify},
    watch::Signal,
};
use axlauncher_network_spi::DownloadEvent;
use axlauncher_network_spi::{DownloadObservation, Gate, Network, Role, Tier};
use axlauncher_storage::AtomicFile;
use std::num::NonZeroUsize;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering::Relaxed},
};
use std::time::Duration;
use url::{Origin, Url};

struct Target<'a> {
    url: String,
    origin: Origin,
    host: Quota,
    _global: Option<Lease>,
    _mirror: Option<Lease>,
    _cold: Option<Box<dyn Send>>,
    _file: Option<tokio::sync::MutexGuard<'a, usize>>,
}
impl<Net: Network> Transfer<'_, Net> {
    pub(crate) fn lost_race(&self) {
        if self.signal.dispatched() {
            self.network
                .observe_download(self.source, DownloadObservation::LostRace);
        }
    }
    fn hedge_won(&self) {
        self.resources.hedges.record_win();
        (Net::DOWNLOAD_EVENT)(self.network, DownloadEvent::HedgeWon);
    }

    fn target(&self, cold: bool, range: bool, previous: Option<&str>) -> Option<Target<'_>> {
        let plan = self.plan;
        let mut file = plan.budget.try_hedge(range)?;
        if self.resources.limited() {
            return None;
        }
        let global = if range {
            None
        } else {
            Some(self.resources.hedges.try_lease()?)
        };
        let permit = if cold {
            Some((Net::TRY_COLD_RACE)()?)
        } else {
            None
        };
        let mut items =
            self.network
                .download_candidates(plan.job.sources, plan.trusted, plan.job.size);
        items.sort_by_key(|c| {
            (
                Url::parse(&c.url).is_ok_and(|u| u.origin() == *self.origin),
                c.tier,
            )
        });
        let (url, origin, host, mirror) = items
            .into_iter()
            .filter(|c| previous != Some(&c.url))
            .find_map(|c| self.available(c, cold, range))?;
        *file += 1;
        if !range {
            (Net::DOWNLOAD_EVENT)(self.network, DownloadEvent::HedgeStarted);
        }
        Some(Target {
            url,
            origin,
            host,
            _global: global,
            _mirror: mirror,
            _file: (!range).then_some(file),
            _cold: permit,
        })
    }
    fn available(
        &self,
        c: axlauncher_network_spi::DownloadCandidate,
        cold: bool,
        range: bool,
    ) -> Option<(String, Origin, Quota, Option<Lease>)> {
        let parsed = Url::parse(&c.url).ok()?;
        let origin = parsed.origin();
        let same = origin == *self.origin;
        if self.plan.budget.excluded(&c.url)
            || range && self.plan.budget.whole_only(&c.url)
            || c.gate != Gate::Ready
            || self.network.download_estimate(&c.url).unresponsive
            || same
                && (c.community
                    || cold
                    || c.role == Role::Mirror
                    || range
                        && (self.plan.budget.interrupted(self.source)
                            || !self.signal.has_headers() && !self.plan.budget.has_fast_peer()
                            || self.plan.budget.remaining(&c.url) <= 2))
            || cold && c.tier == Tier::Fallback
            || range && self.asset && c.role == Role::Mirror
            || self.resources.cooldown(&origin, Duration::ZERO).is_some()
        {
            return None;
        }
        let key = parsed.host_str()?;
        let limit = self.network.download_host(key).limit.min(self.plan.limit);
        let host = self.plan.hosts.for_key(key.to_owned(), limit);
        if same && !range && !self.can_duplicate_whole(&host) {
            return None;
        }
        let mirror = if c.community {
            Some(
                self.resources
                    .mirror_hedges
                    .for_key(key.to_owned(), NonZeroUsize::new(limit.get() / 2)?)
                    .try_lease()?,
            )
        } else {
            None
        };
        Some((c.url, origin, host, mirror))
    }
    fn can_duplicate_whole(&self, host: &Quota) -> bool {
        let job = self.plan.job;
        // A slow queue of small files often shares one HTTP/2 connection.
        // Keep the available slots for distinct objects while peers are still busy.
        let busy = crate::profile::batch(job.purpose)
            && crate::profile::tiny(job.size)
            && (host.active() > 1 || self.signal.queued.load(Relaxed));
        !busy && !host.full()
    }
    fn backup<'a>(
        &'a self,
        target: &'a Target<'_>,
        attempts: &'a Attempts,
        share: Option<&'a crate::weighted::FileShare<'a>>,
    ) -> Transfer<'a, Net> {
        Transfer {
            source: &target.url,
            origin: &target.origin,
            host: &target.host,
            attempts,
            signal: Signal::default(),
            plan: self.plan,
            resources: self.resources,
            network: self.network,
            protocol: self.protocol,
            asset: self.asset,
            lane: self.lane,
            share,
        }
    }
    pub(crate) async fn compete(
        &self,
        primary: impl Future<Output = Result<AtomicFile, TransferError>>,
        check: Option<&Verification>,
        written: &AtomicU64,
    ) -> Result<AtomicFile, TransferError> {
        if self.signal.probing || !self.hedges_allowed() {
            return primary.await;
        }
        let mut primary = std::pin::pin!(primary);
        let cold = tokio::select! {
            biased;
            result = &mut primary => return result,
            cold = self.slow(&self.signal, self.plan.job.size) => cold,
        };
        if self.signal.ranged.load(Relaxed) {
            return primary.await;
        }
        self.race_whole(primary, check, written, cold).await
    }

    async fn race_whole(
        &self,
        mut primary: impl Future<Output = Result<AtomicFile, TransferError>> + Unpin,
        check: Option<&Verification>,
        written: &AtomicU64,
        cold: bool,
    ) -> Result<AtomicFile, TransferError> {
        let mut previous = None;
        while let Some(target) = self.target(cold, false, previous.as_deref()) {
            let attempts = Attempts::default();
            let share = self.share.map(|_| self.plan.shares.register(None, 1));
            let other = self.backup(&target, &attempts, share.as_ref());
            let progress = Arc::new(AtomicU64::default());
            let mut backup = Box::pin(other.duplicate(check, &progress));
            let result = tokio::select! {
                biased;
                result = &mut primary => match result {
                    Ok(stage) => {
                        other.lost_race();
                        return Ok(stage);
                    }
                    Err(error @ TransferError::Disk(_)) => return Err(error),
                    Err(error) => match backup.await {
                        Ok(file) => {
                            if matches!(error, TransferError::IntegrityMismatch(_)) {
                                self.network.observe_download(self.source, DownloadObservation::IntegrityMismatch);
                            }
                            Ok(file)
                        }
                        Err(_) => Err(error),
                    },
                },
                // Poll the primary first. Once it starts verified ranges, release
                // the whole-file request unless it already downloaded half the file.
                result = std::future::poll_fn(|cx| {
                    if self.signal.ranged.load(Relaxed) && self.plan.trusted
                        && self.plan.job.size.is_some_and(|size| progress.load(Relaxed) < size / 2)
                    {
                        return std::task::Poll::Ready(None);
                    }
                    backup.as_mut().poll(cx).map(Some)
                }) => match result {
                    None => {
                        other.lost_race();
                        break;
                    }
                    Some(Ok(stage)) => {
                        self.network.observe_download(self.source, DownloadObservation::LostRace);
                        Ok(stage)
                    }
                    Some(Err(_)) => break,
                },
                _ = other.slow(&other.signal, self.plan.job.size), if previous.is_none() && self.plan.job.sources.len() > 1 =>{
                    other.lost_race();
                    previous=Some(target.url.clone());
                    continue;
                }
            };
            let file = result?;
            self.hedge_won();
            written.store(progress.load(Relaxed), Relaxed);
            return Ok(file);
        }
        primary.await
    }
    async fn duplicate(
        &self,
        check: Option<&Verification>,
        progress: &Arc<AtomicU64>,
    ) -> Result<AtomicFile, TransferError> {
        let job = self.plan.job;
        let result = if let Some(asset) = SmallAsset::for_job(job).filter(|_| check.is_none()) {
            self.buffered_asset(asset, progress).await
        } else {
            let mut file = Stage::create(job.destination).await?;
            let stage = Stage::new(&mut file, progress)?;
            let connection = self.open(None, false, None).await?;
            self.whole(connection, &stage).await?;
            verify(file.file(), job, check).await.map(|()| file)
        };
        if matches!(result, Err(TransferError::IntegrityMismatch(_))) {
            self.network
                .observe_download(self.source, DownloadObservation::IntegrityMismatch);
        }
        result
    }
    async fn slow(&self, signal: &Signal, size: Option<u64>) -> bool {
        let estimate = self.network.download_estimate(self.source);
        slow::slow(
            signal,
            estimate,
            size,
            &self.resources.rates[crate::profile::rate_group(self.plan.job.purpose)],
            || self.resources.endgame(self.lane),
        )
        .await
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/hedge.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/hedge/overlap.rs"]
mod overlap;

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/hedge/paths.rs"]
mod path_tests;
