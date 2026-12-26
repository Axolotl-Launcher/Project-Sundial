// SPDX-FileCopyrightText: 2026 Axolotl Team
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
        let disk = Arc::new(Mutex::new(()));
        let held = disk.clone().lock_owned().await;
        let writer = blocking(|| Ok(42));
        let download = ACTIVE_DISK_WORK.scope(disk, journal.checkpoint_during(writer));
        let mut download = std::pin::pin!(download);

        // A write queues first. The two-second timer then queues a
        // checkpoint behind it while the first disk permit is still busy.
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
