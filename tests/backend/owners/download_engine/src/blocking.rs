// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::thread;

use super::*;

#[test]
fn runs_off_the_runtime_thread() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let worker = runtime
        .block_on(blocking(|| Ok(thread::current().id())))
        .unwrap();
    assert_ne!(worker, thread::current().id());
}

#[test]
fn runs_inline_without_a_runtime() {
    let worker = futures::executor::block_on(blocking(|| Ok(thread::current().id()))).unwrap();
    assert_eq!(worker, thread::current().id());
}

#[test]
fn converts_a_blocking_panic_to_an_io_error() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let error = runtime
        .block_on(blocking::<()>(|| panic!("test panic")))
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::Other);
}

#[test]
fn checkpoint_keeps_polling_a_writer_already_waiting_for_disk() {
    use crate::resume::{Resume, identity};
    use crate::retry_tests::{PRIMARY, job, paused};
    use axlauncher_storage::DataDir;
    use futures::poll;
    use std::time::Duration;

    paused(async {
        let root = crate::test_tempfile::tempdir().unwrap();
        let data = DataDir::isolated(root.path()).unwrap();
        let path = root.path().join("item");
        let size = 8 * 1024 * 1024;
        let id = identity(size, &"a".repeat(40)).unwrap().unwrap();
        let journal = Resume::default();
        let file = journal
            .open(&data, job(&path, &[PRIMARY], size), id, None)
            .await
            .unwrap()
            .unwrap();
        let disk = Arc::new(DiskScope::default());
        let held = disk.queue.clone().lock_owned().await;
        let writer = blocking(|| Ok(42));
        let download = ACTIVE_DISK_WORK.scope(disk, journal.checkpoint_during(writer));
        let mut download = std::pin::pin!(download);

        assert!(poll!(&mut download).is_pending());
        tokio::time::advance(Duration::from_millis(2100)).await;
        assert!(poll!(&mut download).is_pending());
        drop(held);

        tokio::time::resume();
        let value = tokio::time::timeout(Duration::from_secs(2), download)
            .await
            .expect("checkpoint stopped polling the writer ahead of it in the disk queue")
            .unwrap();
        assert_eq!(value, 42);
        drop(file);
        journal.discard().await.unwrap();
    });
}

fn with_busy_disk_pool(test: impl AsyncFnOnce(std::sync::mpsc::Sender<()>)) {
    use std::sync::mpsc;
    use std::time::Duration;

    let runtime = tokio::runtime::Builder::new_current_thread()
        .max_blocking_threads(1)
        .enable_time()
        .build()
        .unwrap();
    let (started, ready) = mpsc::channel();
    let (release, gate) = mpsc::channel();
    let timeout = Duration::from_secs(5);
    let busy = runtime.spawn_blocking(move || {
        started.send(()).unwrap();
        gate.recv_timeout(timeout).unwrap();
    });
    ready.recv_timeout(timeout).unwrap();
    runtime.block_on(async {
        tokio::time::timeout(timeout, test(release)).await.unwrap();
        busy.await.unwrap();
    });
}

fn cancel_queued(work: impl Future<Output = io::Result<()>>) {
    with_busy_disk_pool(async move |release| {
        let (cancel, cancelled) = oneshot::channel();
        let operation = until_cancelled(work, async { cancelled.await.unwrap() });
        let mut operation = std::pin::pin!(operation);
        assert!(futures::poll!(&mut operation).is_pending());
        cancel.send(()).unwrap();
        assert!(futures::poll!(&mut operation).is_pending());
        release.send(()).unwrap();
        assert!(operation.await.is_none());
    });
}

#[test]
fn dropping_one_range_waiter_keeps_submitted_bytes_for_the_live_transfer() {
    let root = crate::test_tempfile::tempdir().unwrap();
    let path = root.path().join("prefix");
    let queued = path.clone();
    with_busy_disk_pool(async move |release| {
        let work = async {
            let mut write = Box::pin(blocking(move || std::fs::write(queued, b"prefix")));
            assert!(futures::poll!(&mut write).is_pending());
            drop(write);
            release.send(()).unwrap();
        };
        assert_eq!(
            until_cancelled(work, std::future::pending()).await,
            Some(())
        );
    });
    assert_eq!(std::fs::read(path).unwrap(), b"prefix");
}

#[test]
fn cancelled_queued_disk_work_never_writes_and_releases_its_permit() {
    let root = crate::test_tempfile::tempdir().unwrap();
    let path = root.path().join("pending");
    let queued = path.clone();
    cancel_queued(blocking(move || std::fs::write(queued, b"unexpected")));
    assert!(!path.exists());
    let retry = path.clone();
    futures::executor::block_on(until_cancelled(
        blocking(move || std::fs::write(retry, b"retry")),
        std::future::pending(),
    ))
    .unwrap()
    .unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"retry");
}

#[test]
fn queued_cleanup_of_invalid_data_finishes_before_cancellation_returns() {
    let root = crate::test_tempfile::tempdir().unwrap();
    let path = root.path().join("invalid");
    std::fs::write(&path, b"corrupt").unwrap();
    let queued = path.clone();
    cancel_queued(cleanup(move || std::fs::remove_file(queued)));
    assert!(!path.exists());
}
