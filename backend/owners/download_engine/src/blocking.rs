// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::io;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use tokio::sync::{Mutex, oneshot};

#[derive(Default)]
struct DiskScope {
    queue: Arc<Mutex<()>>,
    cancelled: AtomicBool,
}

tokio::task_local! {
    static ACTIVE_DISK_WORK: Arc<DiskScope>;
}

// no-trace: The transfer owner reports cancellation after the disk scope drains.
pub(crate) async fn until_cancelled<T>(
    work: impl Future<Output = T>,
    cancelled: impl Future<Output = ()>,
) -> Option<T> {
    let disk = Arc::new(DiskScope::default());
    let result = tokio::select! {
        biased;
        () = cancelled => {
            disk.cancelled.store(true, Ordering::Release);
            None
        },
        result = ACTIVE_DISK_WORK.scope(disk.clone(), work) => Some(result),
    };
    drop(disk.queue.lock().await);
    result
}

// no-trace: Per-buffer disk admission runs inside the transfer trace.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    scoped_blocking(DiskWork::Transfer, work).await
}

// no-trace: Cleanup runs inside the transfer and returns its I/O result to the owner.
pub(crate) async fn cleanup(
    work: impl FnOnce() -> io::Result<()> + Send + 'static,
) -> io::Result<()> {
    scoped_blocking(DiskWork::Cleanup, work).await
}

enum DiskWork {
    Transfer,
    Cleanup,
}

async fn scoped_blocking<T: Send + 'static>(
    kind: DiskWork,
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    let Ok(disk) = ACTIVE_DISK_WORK.try_with(Arc::clone) else {
        return run_blocking(work).await;
    };
    let guard = disk.queue.clone().lock_owned().await;
    let (send, receive) = oneshot::channel();
    run_blocking(move || {
        if matches!(kind, DiskWork::Transfer) && disk.cancelled.load(Ordering::Acquire) {
            drop(work);
        } else {
            drop(send.send(work()));
        }
        drop(guard);
        Ok(())
    })
    .await?;
    receive.await.map_err(io::Error::other)?
}

async fn run_blocking<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    match tokio::runtime::Handle::try_current() {
        Ok(runtime) => runtime
            .spawn_blocking(work)
            .await
            .map_err(io::Error::other)?,
        Err(_) => work(),
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/download_engine/src/blocking.rs"]
mod tests;
