// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! One speculative request per file. A backup has its own stage and progress.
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
    _global: Lease,
    _mirror: Option<Lease>,
    _cold: Option<Box<dyn Send>>,
    _file: tokio::sync::MutexGuard<'a, usize>,
}
impl<Net: Network> Transfer<'_, Net> {
    fn observe_tail_failure(&self, error: &TransferError) {
        if let TransferError::Body(error) = error {
            self.observe_throttle(error);
        }
    }

    fn lost_race(&self) {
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
        let mut file = plan.budget.try_hedge()?;
        if self.resources.limited() {
            return None;
        }
        let global = self.resources.hedges.try_lease()?;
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
        (Net::DOWNLOAD_EVENT)(self.network, DownloadEvent::HedgeStarted);
        Some(Target {
            url,
            origin,
            host,
            _global: global,
            _mirror: mirror,
            _file: file,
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
            || same && (c.community || cold || range || c.role == Role::Mirror)
            || cold && c.tier == Tier::Fallback
            || range && self.asset && c.role == Role::Mirror
            || self.resources.cooldown(&origin, Duration::ZERO).is_some()
        {
            return None;
        }
        let key = parsed.host_str()?;
        let limit = self.network.download_host(key).limit.min(self.plan.limit);
        let host = self.plan.hosts.for_key(key.to_owned(), limit);
        if host.full() && same {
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
                result = &mut backup => match result {
                    Ok(stage) => {
                        self.network.observe_download(self.source, DownloadObservation::LostRace);
                        Ok(stage)
                    }
                    Err(_) => return primary.await,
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
        crate::watch::slow(
            signal,
            estimate,
            size,
            &self.resources.rates[crate::profile::rate_group(self.plan.job.purpose)],
            || self.resources.endgame(self.lane),
        )
        .await
    }
}

use crate::transfer::SegmentActivity;
use axlauncher_network_spi::ResponseRange;
impl<Net: Network> Transfer<'_, Net> {
    pub(crate) async fn steal(
        &self,
        copy: impl Future<Output = Result<(), TransferError>>,
        stage: &Stage,
        total: u64,
        activity: &SegmentActivity,
    ) -> Result<(), TransferError> {
        if !self.plan.trusted || !self.hedges_allowed() {
            return copy.await;
        }
        let mut primary = Box::pin(copy);
        let cold = tokio::select! {
            biased;
            result=&mut primary=>return result,
            cold=self.slow(&self.signal,Some(activity.unwritten()))=>cold,
        };
        let Some(target) = self.target(cold, true, None) else {
            return primary.await;
        };
        let attempts = Attempts::default();
        let share = self.share.map(|_| self.plan.shares.register(None, 1));
        let other = self.backup(&target, &attempts, share.as_ref());
        let interval = activity.remaining();
        if interval.start >= interval.end {
            return primary.await;
        }
        let expected = ResponseRange { interval, total };
        let response = tokio::select! {
            biased;
            result=&mut primary=>{other.lost_race();return result},
            opened=Box::pin(other.open_for_range(interval,None,false,None))=>opened,
        };
        let Ok(connection) = response else {
            return primary.await;
        };
        if connection
            .response
            .range
            .is_some_and(|range| range.total != total)
        {
            self.plan.budget.exclude(other.source);
        }
        if connection.response.range != Some(expected) || activity.remaining() != interval {
            return primary.await;
        }
        if interval.end - interval.start <= crate::resources::BUFFER_BYTES as u64 {
            return other
                .duplicate_tail(primary, stage, activity, connection, self.source)
                .await;
        }
        // Ownership of the unwritten suffix changes only after validating the new range.
        drop(primary);
        stage.drain().await;
        self.network
            .observe_download(self.source, DownloadObservation::LostRace);
        self.plan.budget.contributed(other.source);
        let result = other
            .copy_segment(stage, expected, None, activity, connection)
            .await;
        if result.is_ok() {
            self.hedge_won();
        }
        result
    }
}

impl<Net: Network> Transfer<'_, Net> {
    async fn duplicate_tail(
        &self,
        mut primary: std::pin::Pin<Box<impl Future<Output = Result<(), TransferError>>>>,
        stage: &Stage,
        activity: &SegmentActivity,
        mut connection: crate::transfer::Connection<'_, impl axlauncher_network_spi::DownloadBody>,
        loser: &str,
    ) -> Result<(), TransferError> {
        let interval = activity.remaining();
        let length = (interval.end - interval.start) as usize;
        let mut backup = std::pin::pin!(async {
            self.resources
                .read_tail(&mut connection.response.body, length)
                .await
                .inspect_err(|error| self.observe_tail_failure(error))
        });
        let (bytes, lease) = tokio::select! {
            biased;
            result = &mut primary => match result {
                Ok(()) => {
                    self.network.observe_download(self.source, DownloadObservation::LostRace);
                    return Ok(());
                }
                Err(error @ TransferError::Disk(_)) => return Err(error),
                Err(error) => match backup.await {
                    Ok(Some(tail)) => tail,
                    Ok(None) | Err(_) => return Err(error),
                },
            },
            result = &mut backup => {
                let Ok(Some(tail)) = result else {
                    return primary.await;
                };
                if activity.remaining() != interval {
                    return primary.await;
                }
                self.network.observe_download(loser, DownloadObservation::LostRace);
                tail
            },
        };
        drop(primary);
        stage.drain().await;
        self.plan.budget.contributed(self.source);
        let offset = (activity.remaining().start - interval.start) as usize;
        activity
            .write_tail(stage, bytes.slice(offset..), lease)
            .await?;
        self.hedge_won();
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/hedge.rs"]
mod tests;
