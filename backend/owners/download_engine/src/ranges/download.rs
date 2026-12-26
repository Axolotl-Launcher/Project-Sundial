// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::future::pending;
use std::sync::Arc;
use std::time::Duration;

use axlauncher_network_spi::{ByteRange, DownloadBody, Network};
use futures::{Stream, StreamExt, stream::FuturesUnordered};
use tokio::{sync::watch, time::Instant};

use super::{
    Profile, RangeProgress, RangeSource,
    ramp::Ramp,
    schedule::{Schedule, Work},
    segments::Segments,
};
use crate::retry::WaitBudget;
use crate::stage::Stage;
use crate::transfer::{Connection, CopyResult, SegmentActivity, Transfer, TransferError};
use crate::weighted::FileShare;

pub(super) async fn download<Net: Network, Body: DownloadBody>(
    transfer: &Transfer<'_, Net>,
    policy: &Profile,
    stage: &Stage,
    progress: &mut RangeProgress,
    initial: Option<(ByteRange, Connection<'_, Body>)>,
    wait: &mut WaitBudget,
) -> Result<(), TransferError> {
    let RangeProgress { source, work } = progress;
    let first = initial.as_ref().map(|(interval, _)| *interval);
    let ramp = Ramp::new(transfer, policy, work, source.total, first);
    let budget = transfer.plan.budget;
    if transfer.plan.trusted && ramp.max >= 8 {
        budget.allow_splits(transfer.source, ramp.max);
    }
    let active = FuturesUnordered::new();
    let mut segments = Segments::new(policy.min_split);
    let (pause, paused) = watch::channel(None);
    if let Some((interval, connection)) = initial {
        active.push(run(
            transfer,
            stage,
            Work::fresh(interval),
            source,
            Some(connection),
            paused.clone(),
            segments.start(interval, true),
        ));
    }
    drive(
        (transfer, ramp),
        work,
        segments,
        active,
        pause,
        wait,
        |item, activity| {
            run(
                transfer,
                stage,
                item,
                source,
                None,
                paused.clone(),
                activity,
            )
        },
    )
    .await
}

async fn drive<F>(
    (transfer, mut ramp): (&Transfer<'_, impl Network>, Ramp),
    work: &mut Schedule,
    mut segments: Segments,
    mut active: FuturesUnordered<F>,
    pause: watch::Sender<Option<u16>>,
    wait: &mut WaitBudget,
    start: impl Fn(Work, Arc<SegmentActivity>) -> F,
) -> Result<(), TransferError>
where
    F: Future<Output = (Work, CopyResult, Arc<SegmentActivity>)>,
{
    let share = transfer.share;
    let budget = transfer.plan.budget;
    let mut cooldown = None;
    let mut demand = ramp.max;
    let mut endgame = false;
    loop {
        let now = Instant::now();
        let parallelism = ramp.width(
            work,
            &segments,
            now,
            transfer.resources.capped_window(transfer.origin),
        );
        if parallelism > demand && work.next_delay().is_some() {
            update_demand(share, &mut demand, parallelism);
        }
        let (slots, allowed) = range_capacity(transfer, parallelism, &mut segments, &mut endgame);
        // The last scheduled stripe may still be waiting for admission. Its
        // credit must not split an existing range while it waits.
        let can_split = !ramp.staged && budget.can_split(transfer.source);
        if cooldown.is_none() {
            let capacity = (allowed, can_split);
            dispatch(work, &mut segments, &active, capacity, now, &start);
        }
        let queued = work.next_delay();
        budget.update_tail(active.len(), queued.is_none());
        let hungry = parallelism.min(slots) > active.len()
            && cooldown.is_none()
            && active.len() >= allowed
            && (queued == Some(Duration::ZERO) || can_split && segments.can_split(now));
        update_demand(
            share,
            &mut demand,
            if hungry { parallelism } else { active.len() },
        );
        if active.is_empty() && !wait_for_work(work, wait, cooldown.take(), allowed).await? {
            return Ok(());
        }
        if active.is_empty() {
            continue;
        }
        let delay = queued.filter(|_| cooldown.is_none() && active.len() < allowed);
        let increase = share.filter(|_| hungry).map(|share| (share, active.len()));
        let Some((item, result, segment)) =
            next_event(&mut active, delay, increase, wait, ramp.next).await
        else {
            continue;
        };
        ramp.completed();
        segments.finish(&segment);
        work.completed(transfer.attempts, item, result, &mut cooldown)?;
        if let Some(status) = cooldown.as_ref().and_then(TransferError::throttle_status)
            && pause.send_if_modified(|current| current.replace(status).is_none())
        {
            budget.pause_splits(transfer.source, active.len());
        }
        if let Some(share) = share {
            share.set_remaining(Some(work.unwritten() + segments.unwritten()));
        }
    }
}

async fn wait_for_work(
    work: &mut Schedule,
    wait: &mut WaitBudget,
    cooldown: Option<TransferError>,
    allowed: usize,
) -> Result<bool, TransferError> {
    if let Some(error) = cooldown {
        return Err(error);
    }
    if allowed == 0
        && let Some(error) = work.exhausted()
    {
        return Err(error);
    }
    work.wait_next(wait).await
}

fn dispatch<F>(
    work: &mut Schedule,
    segments: &mut Segments,
    active: &FuturesUnordered<F>,
    (allowed, can_split): (usize, bool),
    now: Instant,
    start: impl Fn(Work, Arc<SegmentActivity>) -> F,
) {
    for _ in active.len()..allowed {
        let Some(item) = work.next().or_else(|| {
            (can_split && work.next_delay().is_none())
                .then(|| segments.split(now))
                .flatten()
                .map(Work::fresh)
        }) else {
            break;
        };
        let activity = segments.start(item.interval(), false);
        if item.is_recovery() {
            activity.prevent_split();
        }
        active.push(start(item, activity));
    }
}

fn update_demand(share: Option<&FileShare<'_>>, demand: &mut usize, width: usize) {
    if let Some(share) = share
        && *demand != width
    {
        *demand = width;
        share.set_width(width);
    }
}

async fn next_event<T>(
    active: &mut (impl Stream<Item = T> + Unpin),
    delay: Option<Duration>,
    increase: Option<(&FileShare<'_>, usize)>,
    wait: &mut WaitBudget,
    probe: Option<Instant>,
) -> Option<T> {
    let delay = delay.filter(|&delay| wait.allows(delay));
    let started = Instant::now();
    let result = tokio::select! {
        biased;
        completed = active.next() => completed,
        () = wait_retry(delay) => None,
        () = wait_increase(increase) => None,
        () = wait_retry(probe.map(|at| at.saturating_duration_since(Instant::now()))) => None,
    };
    if delay.is_some() {
        wait.charge(started);
    }
    result
}

async fn wait_retry(delay: Option<Duration>) {
    match delay {
        Some(delay) => tokio::time::sleep(delay).await,
        None => pending().await,
    }
}

async fn wait_increase(increase: Option<(&FileShare<'_>, usize)>) {
    match increase {
        Some((share, active)) => share.target_above(active).await,
        None => pending().await,
    }
}

async fn run<Net: Network>(
    transfer: &Transfer<'_, Net>,
    stage: &Stage,
    work: Work,
    source: &RangeSource,
    initial: Option<Connection<'_, impl DownloadBody>>,
    mut pause: watch::Receiver<Option<u16>>,
    activity: Arc<SegmentActivity>,
) -> (Work, CopyResult, Arc<SegmentActivity>) {
    let request = Transfer {
        signal: crate::watch::Signal::default(),
        ..*transfer
    };
    if initial.is_some() {
        request.signal.sent();
        request.signal.received();
    }
    let copying = request.copy_range(stage, source, work.is_recovery(), &activity, initial);
    let status = tokio::select! {
        biased;
        status = pause_range(transfer, &activity, &mut pause) => status,
        result = copying => {
            let result = activity.finish(result);
            return (work, result, activity);
        }
    };
    stage.drain().await;
    let result = activity.finish(Err(TransferError::CoolingDown(status)));
    (work, result, activity)
}

async fn pause_range(
    transfer: &Transfer<'_, impl Network>,
    activity: &SegmentActivity,
    pause: &mut watch::Receiver<Option<u16>>,
) -> u16 {
    let status = pause
        .wait_for(Option::is_some)
        .await
        .expect("active range schedule")
        .expect("cooldown status");
    // Count late successes inside Retry-After without delaying mirror failover.
    if status == 429
        && activity.dispatched()
        && !transfer.plan.budget.unsplit()
        && transfer.plan.job.sources.len() == 1
        && let Some((_, remaining)) = transfer.resources.cooldown(transfer.origin, Duration::ZERO)
    {
        tokio::time::sleep((remaining / 2).min(Duration::from_millis(600))).await;
    }
    status
}

fn range_capacity(
    transfer: &Transfer<'_, impl Network>,
    parallelism: usize,
    segments: &mut Segments,
    endgame: &mut bool,
) -> (usize, usize) {
    let share = transfer.share;
    let remaining = transfer.plan.budget.capacity(transfer.source);
    let slots = segments.request_slots(remaining);
    let tail = transfer.plan.endgame && transfer.resources.endgame(transfer.lane);
    if tail != *endgame {
        *endgame = tail;
        segments.endgame(tail);
        if let Some(s) = share {
            s.set_endgame(tail);
        }
    }
    let allowed = share
        .map_or(parallelism, |share| share.target().max(1))
        .min(parallelism)
        .min(slots.max(usize::from(remaining > 0)));

    (slots, allowed)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/download_engine/src/ranges/download.rs"]
mod tests;
