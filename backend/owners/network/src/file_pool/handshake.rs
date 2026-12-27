// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Allow DNS, TCP and TLS to run while a new connection waits for
//! its origin's next request slot. The request still owns its normal quotas.

use std::time::{Duration, Instant};

use axlauncher_network_spi::{FetchError, Phase, TransportFailure};
use reqwest::ClientBuilder;
use tokio::sync::watch;

tokio::task_local! {
    static ADMITTED: watch::Receiver<bool>;
}

pub(super) fn deferred() -> bool {
    ADMITTED
        .try_with(|admitted| !*admitted.borrow())
        .unwrap_or(false)
}

// A 429 clears the shard's readiness but may leave an idle connection.
// Only the very first attempt can safely rely on the connector alone.
pub(super) async fn reuse(slot: &super::Warmup) -> Result<(), FetchError> {
    if slot.used.swap(true, std::sync::atomic::Ordering::AcqRel) {
        wait()
            .await
            .map_err(|error| FetchError::Retryable(error.to_string()))?;
    }
    Ok(())
}

async fn wait() -> Result<(), watch::error::RecvError> {
    if let Ok(mut admitted) = ADMITTED.try_with(Clone::clone)
        && !*admitted.borrow_and_update()
    {
        admitted.changed().await?;
    }
    Ok(())
}

// Both the transport deadline and the health estimate start at admission.
// Continue polling the connector so DNS and TLS still overlap the wait.
pub(crate) async fn response<T>(
    timeout: Duration,
    request: impl Future<Output = T>,
) -> (Result<T, FetchError>, Duration) {
    let mut started = Instant::now();
    let deadline = async {
        if deferred() {
            wait()
                .await
                .map_err(|error| FetchError::Retryable(error.to_string()))?;
            started = Instant::now();
        }
        tokio::time::sleep(timeout).await;
        Err(FetchError::Transport {
            kind: TransportFailure::Timeout(Phase::Response),
            detail: "download response timed out".into(),
        })
    };
    let result = tokio::select! {
        biased;
        expired = deadline => expired,
        result = request => Ok(result),
    };
    (result, started.elapsed())
}

pub(super) fn client(builder: ClientBuilder) -> ClientBuilder {
    builder.connector_layer(
        tower::ServiceBuilder::new().and_then(|connection| async move {
            wait().await?;
            Ok(connection)
        }),
    )
}

impl super::FileClients {
    pub(crate) async fn prepare<T, E: From<FetchError>>(
        &self,
        admission: impl Future<Output = Result<(), E>>,
        request: impl Future<Output = Result<T, FetchError>>,
    ) -> Result<T, E> {
        let mut admission = std::pin::pin!(admission);
        if let std::task::Poll::Ready(result) = futures::poll!(&mut admission) {
            result?;
            return request.await.map_err(E::from);
        }
        // Injected clients do not have our connector layer.
        if self.factory.is_none() {
            admission.await?;
            return request.await.map_err(E::from);
        }
        let (release, admitted) = watch::channel(false);
        let mut request = std::pin::pin!(ADMITTED.scope(admitted, request));
        tokio::select! {
            // A throttle can return an idle connection to the pool in the
            // same poll. Cancel the waiter before it can reuse that socket.
            biased;
            result = admission => result?,
            // DNS and handshake failures can arrive before admission.
            response = &mut request => return response.map_err(E::from),
        }
        release.send_replace(true);
        request.await.map_err(E::from)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/network/src/file_pool/handshake.rs"]
mod tests;
