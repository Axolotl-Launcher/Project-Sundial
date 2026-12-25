// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    Client,
    model::{Change, Method, Reply},
};
use std::time::Duration;

#[tokio::test]
async fn waiting_for_a_browser_allows_reads_and_shutdown_releases_the_listener() {
    let directory = tempfile::tempdir().unwrap();
    let runtime = AccountRuntime::default();
    let data = DataDir::isolated(directory.path())
        .unwrap()
        .with_isolated_accounts();
    let client = Client::new(data, runtime.clone(), DnsResolution::default);
    let (initial, _) = client.change(Change::Read, None).await.unwrap();
    for shutdown in [false, true] {
        exercise_wait(&client, &runtime, &initial, shutdown).await;
    }
    assert!(client.change(Change::Read, None).await.is_err());
}

async fn exercise_wait(
    client: &Client,
    runtime: &AccountRuntime,
    initial: &crate::model::AccountSnapshot,
    shutdown: bool,
) {
    let commit = Cancellation::default();
    let action = Action::Microsoft {
        method: Method::Browser,
        expected: None,
        proxy: None,
    };
    let started = tokio::sync::Notify::new();
    let login = client.sign_in(
        action,
        &commit,
        Box::new(|_| panic!("cancelled sign-in committed")),
        |stage| {
            assert!(matches!(stage, Reply::Browser { .. }));
            started.notify_one()
        },
    );
    let read = async {
        started.notified().await;
        let (snapshot, _) = client.change(Change::Read, None).await.unwrap();
        assert!(&snapshot == initial);
        if shutdown {
            runtime.shutdown().unwrap().join().unwrap()
        } else {
            commit.cancel()
        }
    };
    let (reply, ()) =
        tokio::time::timeout(Duration::from_secs(10), async { tokio::join!(login, read) })
            .await
            .unwrap();
    assert!(reply.unwrap().is_none());
}

#[tokio::test]
async fn dropping_a_response_does_not_drop_the_commit() {
    let directory = tempfile::tempdir().unwrap();
    let runtime = AccountRuntime::default();
    let data = DataDir::isolated(directory.path())
        .unwrap()
        .with_isolated_accounts();
    let client = Client::new(data.clone(), runtime.clone(), DnsResolution::default);
    let (sender, receiver) = mpsc::channel(1);
    drop(receiver);
    let (sent, received) = tokio::sync::oneshot::channel();
    runtime
        .submit(Request {
            data,
            dns: DnsResolution::default(),
            action: Action::Change(Change::AddOffline {
                name: "Test".into(),
                uuid: String::new(),
            }),
            cancel: Cancellation::default(),
            reply: Responder::new(
                sender,
                Some(Box::new(move |commit| sent.send(commit).unwrap())),
            ),
        })
        .unwrap();
    let commit = received.await.unwrap();
    assert!(commit.selection().is_some());
    assert!(
        client
            .change(Change::Read, None)
            .await
            .unwrap()
            .0
            .selected()
            .is_some()
    );
    runtime.shutdown().unwrap().join().unwrap();
}

#[tokio::test]
async fn a_full_queue_rejects_new_work_and_a_stopped_thread_reloads_saved_accounts() {
    let directory = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(directory.path())
        .unwrap()
        .with_isolated_accounts();
    let runtime = AccountRuntime::default();
    let client = Client::new(data.clone(), runtime.clone(), DnsResolution::default);
    let (saved, _) = client
        .change(
            Change::AddOffline {
                name: "Saved".into(),
                uuid: String::new(),
            },
            None,
        )
        .await
        .unwrap();
    runtime.shutdown().unwrap().join().unwrap();

    // Hold the only slot, then simulate a service exit before the queued request is handled.
    let (sender, receiver) = mpsc::channel(1);
    let (release, wait) = std::sync::mpsc::channel::<()>();
    let thread = std::thread::spawn(move || {
        wait.recv().unwrap();
        drop(receiver);
    });
    let runtime = AccountRuntime(Arc::new(Mutex::new(State::Running {
        sender,
        thread,
        stop: Cancellation::default(),
    })));
    let client = Client::new(data.clone(), runtime.clone(), DnsResolution::default);
    let (reply, mut queued) = mpsc::channel(1);
    runtime
        .submit(Request {
            data,
            dns: DnsResolution::default(),
            action: Action::Change(Change::Read),
            cancel: Cancellation::default(),
            reply: Responder::new(reply, None),
        })
        .unwrap();
    assert!(
        client
            .change(Change::Read, None)
            .await
            .is_err_and(|error| error.contains("busy"))
    );
    release.send(()).unwrap();
    assert!(queued.recv().await.is_none());
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while matches!(&*runtime.0.lock().unwrap(), State::Running { thread, .. } if !thread.is_finished())
    {
        assert!(std::time::Instant::now() < deadline);
        tokio::task::yield_now().await;
    }
    let (reloaded, _) = client.change(Change::Read, None).await.unwrap();
    assert!(reloaded == saved);
    runtime.shutdown().unwrap().join().unwrap();
}
