// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Catch up to a slow segment before committing to a replacement response.

use super::{
    Attempts, DownloadEvent, DownloadObservation, Duration, Lease, Network, Stage, Target,
    Transfer, TransferError,
};
use crate::transfer::SegmentActivity;
use crate::transfer::{Ahead, Connection};
use axlauncher_network_spi::{DownloadBody, RangeRequest, ResponseRange};

struct PreparedRange<'a, B> {
    connection: Connection<'a, B>,
    ahead: Option<Ahead>,
    _lease: Lease,
}

impl<Net: Network> Transfer<'_, Net> {
    // A lost first response must not hold every other stripe. Race only
    // the headers, and keep the original request if the backup fails.
    pub(crate) async fn open_first_range(
        &self,
        expected: ResponseRange,
        recovery: bool,
        parallel: bool,
    ) -> Result<Connection<'_, impl DownloadBody>, TransferError> {
        let mut first =
            std::pin::pin!(self.open_for_range(expected.interval, None, recovery, None));
        if !parallel || !self.hedges_allowed() {
            return first.await;
        }
        let cold = tokio::select! {
            biased;
            response = &mut first => return response,
            cold = self.slow(&self.signal, Some(expected.total)) => cold,
        };
        let Some(_lease) = self.header_backup(cold) else {
            return first.await;
        };
        let retry = self.open_for_range(expected.interval, None, false, None);
        tokio::select! {
            biased;
            response = &mut first => response,
            response = retry => match response {
                Ok(connection) if connection.response.range.is_none_or(|r| r == expected) => {
                    self.hedge_won();
                    Ok(connection)
                }
                _ => first.await,
            }
        }
    }

    fn header_backup(&self, cold: bool) -> Option<Lease> {
        let plan = self.plan;
        if self.resources.limited()
            || self.resources.capped_window(self.origin).is_some()
            || plan.budget.remaining(self.source) <= 2
        {
            return None;
        }
        let origin = self
            .network
            .download_candidates(plan.job.sources, plan.trusted, plan.job.size)
            .into_iter()
            .find(|c| c.url == self.source)?;
        self.available(origin, cold, false)?;
        let mut count = plan.budget.try_hedge(true)?;
        let lease = self.resources.hedges.try_lease()?;
        *count += 1;
        (Net::DOWNLOAD_EVENT)(self.network, DownloadEvent::HedgeStarted);
        Some(lease)
    }

    async fn range_target(&self, activity: &SegmentActivity) -> Option<Target<'_>> {
        let mut lag = std::pin::pin!(self.plan.budget.lagging(&self.signal, activity));
        let mut slow = std::pin::pin!(self.slow(&self.signal, Some(activity.unwritten())));
        let cold = tokio::select! {
            cold = &mut slow => Some(cold),
            () = &mut lag => None,
        };
        // Warm streams can briefly outrun newer ones on a shared link.
        // Keep watching for an actual stall before duplicating a moving
        // request at the same source. Independent sources can still race.
        if cold.is_none() && self.plan.job.sources.len() == 1 && self.signal.moving() {
            return self.target(slow.await, true, None);
        }
        let target = self.target(cold.unwrap_or(false), true, None);
        if target.is_some() {
            return target;
        }
        if self.plan.budget.reserve_for_tail() {
            self.plan.budget.wait_for_tail().await;
            // Recheck current speed after the earlier burst of congestion has cleared.
            self.plan.budget.lagging(&self.signal, activity).await;
        } else if cold.is_some() && !self.signal.has_headers() {
            lag.await;
        } else {
            return None;
        }
        self.target(false, true, None)
    }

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
        let Some(target) = (tokio::select! {
            biased;
            result = &mut primary => return result,
            target = self.range_target(activity) => target,
        }) else {
            return primary.await;
        };
        let attempts = Attempts::default();
        let share = self.share.map(|_| self.plan.shares.register(None, 1));
        let other = self.backup(&target, &attempts, share.as_ref());
        let Some(PreparedRange {
            mut connection,
            ahead,
            _lease,
        }) = (tokio::select! {
            biased;
            result = &mut primary => {
                other.lost_race();
                return result;
            }
            reply = other.prepare_range(total, activity) => reply,
        })
        else {
            drop(target);
            return primary.await;
        };
        let Some(ahead) = ahead else {
            return other
                .duplicate_tail(primary, stage, activity, connection, self.source)
                .await;
        };
        drop(primary);
        stage.drain().await;
        if self.source != other.source {
            self.network
                .observe_download(self.source, DownloadObservation::LostRace);
            self.plan.budget.contributed(other.source);
        }
        let result = other
            .finish_ahead(&mut connection.response.body, stage, activity, ahead)
            .await;
        if result.is_ok() {
            self.hedge_won();
        }
        result
    }

    async fn prepare_range<'a>(
        &'a self,
        total: u64,
        activity: &SegmentActivity,
    ) -> Option<PreparedRange<'a, impl DownloadBody>> {
        // Snapshot the offset only after admission. The primary keeps making progress while queued.
        let admission = self.admit(false, None).await.ok()?;
        let mut interval = activity.remaining();
        let small = interval.end - interval.start <= crate::resources::BUFFER_BYTES as u64;
        if !small {
            // A reserved write might still be waiting for the disk lock at handoff.
            interval.start = activity.committed();
        }
        if interval.start >= interval.end
            || small && activity.committed() != interval.start
            || self.resources.limited()
            || self.plan.budget.remaining(self.source) <= 2
        {
            return None;
        }
        let lease = self.resources.hedges.try_lease()?;
        (Net::DOWNLOAD_EVENT)(self.network, DownloadEvent::HedgeStarted);
        let expected = ResponseRange { interval, total };
        let range = RangeRequest {
            interval,
            if_range: None,
        };
        let mut connection = Box::pin(self.dispatch(admission, Some(range))).await.ok()?;
        let received = connection.response.range;
        if received.is_some_and(|range| range.total != total) {
            self.plan.budget.exclude(self.source);
        }
        let live = activity.remaining();
        if received != Some(expected) || live.end != interval.end || small && live != interval {
            return None;
        }
        if small {
            return Some(PreparedRange {
                connection,
                ahead: None,
                _lease: lease,
            });
        }
        let scout = self.read_ahead(&mut connection.response.body, activity, interval);
        let result = tokio::time::timeout(Duration::from_millis(750), scout).await;
        let Some(ahead) = result.ok().flatten() else {
            self.lost_race();
            return None;
        };
        Some(PreparedRange {
            connection,
            ahead: Some(ahead),
            _lease: lease,
        })
    }

    fn observe_tail_failure(&self, error: &TransferError) {
        if let TransferError::Body(error) = error {
            self.observe_throttle(error, None);
        }
    }

    async fn duplicate_tail(
        &self,
        mut primary: std::pin::Pin<Box<impl Future<Output = Result<(), TransferError>>>>,
        stage: &Stage,
        activity: &SegmentActivity,
        mut connection: Connection<'_, impl DownloadBody>,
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
