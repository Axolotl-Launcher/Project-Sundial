// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Only a response accepted by the caller can settle a race.
use super::ReqwestNetwork;
use axlauncher_network_spi::{
    DownloadObservation, FetchError, FetchKind, Gate, Phase, Tier, TransportFailure,
};
use std::{
    pin::pin,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tokio::time::{sleep, timeout};

static CAPPED: AtomicBool = AtomicBool::new(false);
static COLD: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);

pub fn set_download_cap_active(active: bool) {
    CAPPED.store(active, Ordering::Relaxed);
}
pub fn cold_race() -> Option<tokio::sync::SemaphorePermit<'static>> {
    COLD.try_acquire().ok()
}

impl ReqwestNetwork {
    pub(super) async fn race<T, E>(
        &self,
        url: &str,
        kind: FetchKind,
        accept: impl Fn(Result<Vec<u8>, FetchError>) -> Result<T, E>,
    ) -> Result<T, E> {
        let Some(mirrors) = &self.mirrors else {
            return accept(self.fetch_exact(url, self.metadata_timeout).await);
        };
        let retries =
            if kind == FetchKind::UnverifiedMetadata && mirrors.alternate(url, kind).is_none() {
                2
            } else {
                1
            };
        let run = rounds(
            &self.health,
            url,
            kind,
            async |source| accept(self.fetch_exact(source, None).await),
            mirrors,
            retries,
        );

        timeout(Duration::from_secs(30), run)
            .await
            .unwrap_or_else(|_| {
                accept(Err(FetchError::Transport {
                    kind: TransportFailure::Timeout(Phase::Response),
                    detail: "metadata deadline exceeded".into(),
                }))
            })
    }
}
async fn rounds<T, E>(
    health: &super::health::Book,
    url: &str,
    kind: FetchKind,
    fetch: impl AsyncFn(&str) -> Result<T, E>,
    mirrors: &super::mirrors::Mirrors,
    retries: u8,
) -> Result<T, E> {
    let mut round = 0;
    loop {
        let items = mirrors.candidates(health, &[url], kind, Some(0));
        let mut ready = items
            .iter()
            .filter(|c| c.tier == Tier::Primary && !matches!(c.gate, Gate::Open(_)));
        let first = ready.next().map_or(url, |c| c.url.as_str());
        let second = ready.next().map(|c| c.url.as_str());
        let estimate = health.snapshot(first).estimate.ttfb;
        let delay = estimate.map_or(Duration::from_millis(250), |d| {
            (d * 2).clamp(Duration::from_millis(300), Duration::from_millis(1500))
        });
        let result = stagger(first, second, delay, estimate.is_none(), &fetch, |loser| {
            health.observe(loser, DownloadObservation::LostRace)
        })
        .await;
        if result.is_ok() || round == retries {
            return result;
        }
        round += 1;
        sleep(Duration::from_millis(500)).await;
    }
}

async fn stagger<T, E>(
    first: &str,
    second: Option<&str>,
    delay: Duration,
    cold: bool,
    fetch: impl AsyncFn(&str) -> Result<T, E>,
    lost: impl Fn(&str),
) -> Result<T, E> {
    let Some(second) = second else {
        return fetch(first).await;
    };
    let mut primary = pin!(fetch(first));
    tokio::select! {biased;
    result=&mut primary=>return match result{Ok(v)=>Ok(v),Err(e)=>fetch(second).await.map_err(|_|e)},
    ()=sleep(delay)=>{}
    }
    let permit = cold.then(cold_race);
    if CAPPED.load(Ordering::Relaxed) || matches!(permit, Some(None)) {
        return match primary.await {
            Ok(v) => Ok(v),
            Err(e) => fetch(second).await.map_err(|_| e),
        };
    }
    let mut backup = pin!(fetch(second));
    tokio::select! {biased;
    result=&mut primary=>match result{Ok(v)=>{lost(second);Ok(v)},Err(e)=>backup.await.map_err(|_|e)},
    result=&mut backup=>match result{Ok(v)=>{lost(first);Ok(v)},Err(_)=>primary.await},
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/network/src/race.rs"]
mod tests;
