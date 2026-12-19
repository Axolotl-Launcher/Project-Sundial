// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Each worker polls local download futures. The caller supplies the same engine and network pools to both.

use axlauncher_download_spi::DownloadFailure;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// Dispatch owned jobs to two persistent runtimes without moving non-`Send` bodies.
pub struct DownloadWorkers<T> {
    senders: [UnboundedSender<T>; 2],
    next: AtomicUsize,
}

impl<T: Send + 'static> DownloadWorkers<T> {
    /// Start both workers before accepting the first transfer.
    pub fn start<F: Future<Output = ()> + 'static>(run: fn(T) -> F) -> Result<Self, String> {
        Ok(Self {
            senders: [start(0, run)?, start(1, run)?],
            next: AtomicUsize::new(0),
        })
    }

    /// Enqueue a transfer. Dropping the pool lets already submitted jobs drain.
    pub fn submit(&self, request: T) -> Result<(), DownloadFailure> {
        let index = self.next.fetch_add(1, Ordering::Relaxed) % self.senders.len();
        self.senders[index]
            .send(request)
            .map_err(|_| DownloadFailure::Other("The download thread has stopped.".into()))
    }
}

fn start<T: Send + 'static, F: Future<Output = ()> + 'static>(
    id: usize,
    run: fn(T) -> F,
) -> Result<UnboundedSender<T>, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("Could not start the download runtime: {error}"))?;
    let (sender, receiver) = unbounded_channel();
    std::thread::Builder::new()
        .name(format!("axlauncher-downloads-{id}"))
        .spawn(move || serve(runtime, receiver, run))
        .map_err(|error| format!("Could not start the download thread: {error}"))?;
    Ok(sender)
}

fn serve<T: 'static, F: Future<Output = ()> + 'static>(
    runtime: tokio::runtime::Runtime,
    mut requests: UnboundedReceiver<T>,
    run: fn(T) -> F,
) {
    let local = tokio::task::LocalSet::new();
    runtime.block_on(local.run_until(async move {
        while let Some(request) = requests.recv().await {
            drop(tokio::task::spawn_local(run(request)));
        }
    }));
    runtime.block_on(local);
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/download_engine/src/engine/workers.rs"]
mod tests;
