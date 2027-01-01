// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::thread::{ThreadId, current};
use tokio::sync::oneshot;

async fn identify(reply: oneshot::Sender<(ThreadId, usize)>) {
    let engine = crate::DownloadEngine::shared();
    let local = std::rc::Rc::new(current().id());
    tokio::task::yield_now().await;
    assert_eq!(*local, current().id());
    reply
        .send((*local, std::ptr::from_ref(engine).addr()))
        .unwrap();
}

#[tokio::test]
async fn workers_drain_local_futures_and_share_one_engine() {
    let workers = DownloadWorkers::start(identify).unwrap();
    let mut replies = Vec::new();
    for _ in 0..4 {
        let (tx, rx) = oneshot::channel();
        workers.submit(tx).unwrap();
        replies.push(rx);
    }
    drop(workers);
    let results = futures::future::try_join_all(replies).await.unwrap();
    assert_ne!(results[0].0, results[1].0);
    assert_eq!(results[..2], results[2..]);
    assert_eq!(results[0].1, results[1].1);
}
