// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Assign disjoint ranges to ready primary origins. Each peer owns its request leases.
use super::RangeSource;
use crate::{
    resources::Quota,
    retry::Attempts,
    stage::Stage,
    transfer::{Connection, SegmentActivity, Transfer, TransferError},
    watch::Signal,
};
use axlauncher_network_spi::{DownloadBody, DownloadCandidate, Gate, Network, Role, Tier};
use std::time::Duration;
use url::{Origin, Url};

/// Delay before a range peer is considered ready.
const PEER_READY_DELAY: std::time::Duration = Duration::from_millis(350);
/// Retry delay for range peer readiness.
const PEER_READY_RETRY: std::time::Duration = Duration::from_millis(100);

struct Peer {
    url: String,
    origin: Origin,
    host: Quota,
}

impl<Net: Network> Transfer<'_, Net> {
    fn peer(&self, size: u64, index: usize) -> Option<Peer> {
        let plan = self.plan;
        let mut candidates = self
            .network
            .download_candidates(plan.job.sources, true, Some(size));
        candidates.retain(|c| c.tier == Tier::Primary && c.gate == Gate::Ready);
        // Give peers a real range to measure. Later splits can follow the fastest
        // measured route for the remaining bytes, even if it lost the handshake.
        if !self.resources.limited() && index >= candidates.len() {
            return self.measured_peer(candidates);
        }
        let ready: Vec<_> = candidates
            .into_iter()
            .filter_map(|c| self.ready_peer(c))
            .collect();
        let slot = index % (ready.len() + 1);
        ready.into_iter().nth(slot.checked_sub(1)?)
    }
    fn measured_peer(&self, candidates: Vec<DownloadCandidate>) -> Option<Peer> {
        candidates
            .into_iter()
            .filter(|c| {
                self.network
                    .download_estimate(&c.url)
                    .bytes_per_second
                    .is_some()
            })
            .take_while(|c| c.url != self.source || self.host.full())
            .find_map(|c| self.ready_peer(c))
    }
    fn ready_peer(&self, c: DownloadCandidate) -> Option<Peer> {
        let plan = self.plan;
        if self.network.download_estimate(&c.url).unresponsive
            || self.asset && c.role == Role::Mirror
            || plan.budget.excluded(&c.url)
            || plan.budget.whole_only(&c.url)
        {
            return None;
        }
        let parsed = Url::parse(&c.url).ok()?;
        let origin = parsed.origin();
        if origin == *self.origin || self.resources.cooldown(&origin, Duration::ZERO).is_some() {
            return None;
        }
        let key = parsed.host_str()?;
        let limit = self.network.download_host(key).limit.min(plan.limit);
        let host = plan.hosts.for_key(key.to_owned(), limit);
        if host.full() || plan.budget.split_slots(&c.url) == 0 {
            return None;
        }
        Some(Peer {
            url: c.url,
            origin,
            host,
        })
    }
    pub(super) async fn copy_range(
        &self,
        stage: &Stage,
        source: &RangeSource,
        recovery: bool,
        activity: &SegmentActivity,
        initial: Option<Connection<'_, impl DownloadBody>>,
    ) -> Result<(), TransferError> {
        let index = self.plan.budget.next_range();
        if self.plan.trusted
            && index != 0
            && !recovery
            && initial.is_none()
            && let Some(peer) = self.peer(activity.unwritten(), index)
            && let Some(result) = self.try_peer(&peer, stage, activity).await
        {
            return result;
        }
        let copying = self.segment(
            stage,
            source.validator.as_ref(),
            recovery,
            activity,
            initial,
        );
        self.steal(copying, stage, activity).await
    }
    // A slow handshake must not hold the final interval after the primary has
    // already completed a range. The caller retries the same interval once.
    async fn ready_before_peer(&self) {
        tokio::time::sleep(PEER_READY_DELAY).await;
        while !self.plan.budget.has_fast_peer()
            || self.host.full()
            || self.resources.limited()
            || self
                .resources
                .cooldown(self.origin, Duration::ZERO)
                .is_some()
        {
            tokio::time::sleep(PEER_READY_RETRY).await;
        }
    }

    async fn try_peer(
        &self,
        peer: &Peer,
        stage: &Stage,
        activity: &SegmentActivity,
    ) -> Option<Result<(), TransferError>> {
        let attempts = Attempts::default();
        let other = Transfer {
            source: &peer.url,
            origin: &peer.origin,
            host: &peer.host,
            attempts: &attempts,
            signal: Signal::default(),
            ..*self
        };
        let interval = activity.request();
        let admission = other.admit(false, Some(activity)).await.ok()?;
        if self.plan.budget.excluded(&peer.url) {
            return None;
        }
        let request = axlauncher_network_spi::RangeRequest {
            interval,
            if_range: None,
        };
        let connection = tokio::select! {
            biased;
            opened = other.dispatch(admission,Some(request)) => opened.ok()?,
            () = self.ready_before_peer(), if self.hedges_allowed() => {
                other.lost_race();
                return None;
            }
        };
        if connection.response.range.map(|range| range.interval) != Some(interval) {
            self.plan.budget.exclude(&peer.url);
            return None;
        }
        self.plan.budget.contributed(&peer.url);
        let copy = other.copy_segment(stage, None, activity, connection);
        Some(other.steal(copy, stage, activity).await)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/download_engine/src/ranges/peers.rs"]
mod tests;
