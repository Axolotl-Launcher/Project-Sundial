// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{future::Future, sync::OnceLock, time::Duration};

use axlauncher_network::project_images::ImageKind;
pub use axlauncher_network::project_images::ProjectImageError;
use axlauncher_observability::{Metrics, metric, redact_url};
use tokio::{
    runtime::Runtime,
    sync::{Semaphore, oneshot},
    time::Instant,
};
use tracing::Instrument;

const IMAGE_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_ACTIVE_REQUESTS: usize = 8;
static RUNTIME: OnceLock<Result<Runtime, String>> = OnceLock::new();
static REQUESTS: Semaphore = Semaphore::const_new(MAX_ACTIVE_REQUESTS);

pub async fn project_image(url: String) -> Result<Vec<u8>, ProjectImageError> {
    download(url, ImageKind::Description).await
}

pub(in crate::desktop) async fn pack_image(url: String) -> Result<Vec<u8>, ProjectImageError> {
    download(
        url,
        ImageKind::Pack(crate::desktop::name_resolution::current()),
    )
    .await
}

async fn download(url: String, kind: ImageKind) -> Result<Vec<u8>, ProjectImageError> {
    let started = std::time::Instant::now();
    let span = tracing::info_span!("project.image", host = %redact_url(&url));
    let metrics = Metrics::global();
    metrics.counter(metric::NETWORK_REQUESTS).inc();
    let result = run_image_request(
        async move { kind.download(&url).await },
        IMAGE_TIMEOUT,
        &REQUESTS,
    )
    .instrument(span)
    .await;
    metrics
        .histogram(metric::NETWORK_DURATION)
        .observe(started.elapsed());
    if result.is_err() {
        metrics.counter(metric::NETWORK_FAILURES).inc();
    }
    result
}

async fn run_image_request(
    request: impl Future<Output = Result<Vec<u8>, ProjectImageError>> + Send + 'static,
    timeout: Duration,
    requests: &'static Semaphore,
) -> Result<Vec<u8>, ProjectImageError> {
    let deadline = Instant::now() + timeout;
    let runtime = RUNTIME
        .get_or_init(image_runtime)
        .as_ref()
        .map_err(|error| ProjectImageError::Internal(error.clone()))?;
    let transfer = async {
        let _permit = requests
            .acquire()
            .await
            .expect("the image semaphore is never closed");
        request.await
    };
    let (mut reply, response) = oneshot::channel();
    runtime.spawn(async move {
        tokio::select! {
            biased;
            () = reply.closed() => {}
            result = tokio::time::timeout_at(deadline, transfer) => {
                let result = result.unwrap_or_else(|_| {
                    Err(ProjectImageError::Timeout("request deadline elapsed".into()))
                });
                axlauncher_expected_discard::discard_expected(
                    reply.send(result),
                    axlauncher_expected_discard::DiscardReason::ReceiverGone,
                );
            }
        }
    });
    response
        .await
        .map_err(|_| ProjectImageError::Internal("task ended without a response".into()))?
}

fn image_runtime() -> Result<Runtime, String> {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .max_blocking_threads(MAX_ACTIVE_REQUESTS)
        .enable_all()
        .build()
        .map_err(|error| error.to_string())
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/content_catalog/images.rs"]
mod tests;
