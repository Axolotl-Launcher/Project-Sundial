// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Allow DNS, TCP and TLS to run while a new HTTP/1 connection waits for
//! its origin's next request slot. The request still owns its normal quotas.

use axlauncher_network_spi::FetchError;
use reqwest::ClientBuilder;
use tokio::sync::watch;

tokio::task_local! {
    static ADMITTED: watch::Receiver<bool>;
}

pub(super) fn client(builder: ClientBuilder) -> ClientBuilder {
    builder.connector_layer(
        tower::ServiceBuilder::new().and_then(|connection| async move {
            if let Ok(mut admitted) = ADMITTED.try_with(Clone::clone)
                && !*admitted.borrow_and_update()
            {
                admitted.changed().await?;
            }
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
            // Reusing an established connection needs no new handshake.
            response = &mut request => return response.map_err(E::from),
        }
        release.send_replace(true);
        request.await.map_err(E::from)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/network/src/file_pool/handshake.rs"]
mod tests;
