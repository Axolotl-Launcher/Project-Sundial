// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Instant;

use axlauncher_network_spi::auth::{ByteStream, TransportError};
use axlauncher_observability::{Metrics, metric};
use bytes::Bytes;
use futures::Stream;

pub(super) struct TrackedStream {
    inner: ByteStream,
    started: Option<Instant>,
    failure_recorded: bool,
}

impl TrackedStream {
    pub(super) fn new(inner: ByteStream, started: Instant) -> Self {
        Self {
            inner,
            started: Some(started),
            failure_recorded: false,
        }
    }

    fn record_duration(&mut self) {
        if let Some(started) = self.started.take() {
            Metrics::global()
                .histogram(metric::NETWORK_DURATION)
                .observe(started.elapsed());
        }
    }

    fn record_failure(&mut self) {
        if self.failure_recorded {
            return;
        }
        self.failure_recorded = true;
        Metrics::global().counter(metric::NETWORK_FAILURES).inc();
    }
}

impl Stream for TrackedStream {
    type Item = Result<Bytes, TransportError>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let poll = self.inner.as_mut().poll_next(cx);
        match &poll {
            Poll::Ready(Some(Err(_))) => {
                self.record_failure();
                self.record_duration();
            }
            Poll::Ready(None) => self.record_duration(),
            _ => {}
        }
        poll
    }
}

impl Drop for TrackedStream {
    fn drop(&mut self) {
        self.record_duration();
    }
}
