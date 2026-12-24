// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::{
    Client,
    model::{Change, Method},
};
use std::time::Duration;

#[tokio::test]
async fn waiting_for_a_browser_allows_reads_and_shutdown_releases_the_listener() {
    let directory = tempfile::tempdir().unwrap();
    let runtime = AccountRuntime::default();
    let data = DataDir::isolated(directory.path()).unwrap();
    let client = Client::new(data, runtime.clone(), DnsResolution::default);
    let (initial, _) = client.change(Change::Read, None).await.unwrap();
    for shutdown in [false, true] {
        let commit = Cancellation::default();
        let action = Action::Microsoft {
            launcher: initial.launcher(),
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
            assert!(snapshot == initial);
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
    assert!(client.change(Change::Read, None).await.is_err());
}

#[tokio::test]
async fn dropping_a_response_does_not_drop_the_commit() {
    let directory = tempfile::tempdir().unwrap();
    let runtime = AccountRuntime::default();
    let data = DataDir::isolated(directory.path()).unwrap();
    let client = Client::new(data.clone(), runtime.clone(), DnsResolution::default);
    let (snapshot, _) = client.change(Change::Read, None).await.unwrap();
    let (sender, receiver) = mpsc::channel(1);
    drop(receiver);
    let (sent, received) = tokio::sync::oneshot::channel();
    runtime
        .submit(Request {
            data,
            dns: Default::default(),
            action: Action::Change(Change::AddOffline {
                launcher: snapshot.launcher(),
                name: "Test".into(),
                uuid: String::new(),
            }),
            cancel: Default::default(),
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
