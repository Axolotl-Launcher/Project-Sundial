// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::desktop::downloads::TaskState;
use crate::desktop::events::{DesktopEvents, DesktopLifecycle};
use crate::desktop::settings::SettingsSnapshot;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
};

fn fixture<'a>(sources: &'a [&'a str]) -> Release<'a> {
    Release {
        sources,
        size: 2,
        sha512: "9fbbbb5a0f329f9782e2356fa41d89cf9b3694327c1a934d6af2a9df2d7f936ce83717fb513196a4ce5548471708cd7134c2ae99b3c357bcabb2eafc7b9b7570",
        executable: "2689367b205c16ce32ed4200942b8b8b1e262dfc70d9bc9fbc77c49699a4f1df",
        ..SAKURA
    }
}

fn local_transfer(stages: &TaskStages) -> StageDownloader {
    stages
        .stage(StageKind::ContentFiles)
        .downloader(&SettingsSnapshot::download_options(None))
        .with_cancellation(stages.cancellation())
}

async fn serve(listener: TcpListener) {
    for _ in 0..2 {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut lines = BufReader::new(&mut socket);
        let mut request = String::new();
        while lines.read_line(&mut request).await.unwrap() != 0 && !request.ends_with("\r\n\r\n") {}
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .await
            .unwrap();
    }
}

#[test]
fn client_download_runs_only_for_missing_or_corrupt_files() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(tmp.path())
        .unwrap()
        .with_isolated_accounts();
    let mut attempt = Attempt::begin(&events, false).unwrap();
    events.runtime().drive_owner_work(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/test", listener.local_addr().unwrap());
        let server = tokio::spawn(serve(listener));
        let sources = [url.as_str()];
        let release = fixture(&sources);
        let first = attempt
            .acquire(&release, &data, local_transfer)
            .await
            .unwrap();
        let second = attempt
            .acquire(&release, &data, local_transfer)
            .await
            .unwrap();
        assert_eq!(first.executable, second.executable);
        assert_eq!(events.download_center().snapshot().1.len(), 1);
        std::fs::write(&first.executable, b"changed").unwrap();
        let repaired = attempt
            .acquire(&release, &data, local_transfer)
            .await
            .unwrap();
        assert_eq!(std::fs::read(&repaired.executable).unwrap(), b"ok");
        let tasks = events.download_center().snapshot().1;
        assert_eq!(tasks.len(), 2);
        assert!(
            tasks
                .iter()
                .all(|task| task.kind() == DownloadTaskKind::RoomHelper
                    && task.state() == TaskState::Completed)
        );
        server.await.unwrap();
    });
    attempt.finish(Ok(()));
}

#[test]
fn cancelling_the_file_transfer_stops_the_room_before_starting_a_client() {
    assert_helper_download_cancelled(|events| {
        let center = events.download_center();
        let task = center.snapshot().1.remove(0);
        assert!(center.cancel(task.id()));
    });
    assert_helper_download_cancelled(DesktopEvents::stop_room);
}

fn assert_helper_download_cancelled(cancel: impl FnOnce(&DesktopEvents)) {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(tmp.path())
        .unwrap()
        .with_isolated_accounts();
    let mut attempt = Attempt::begin(&events, false).unwrap();
    events.runtime().drive_owner_work(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/test", listener.local_addr().unwrap());
        let sources = [url.as_str()];
        let release = fixture(&sources);
        let center = events.download_center();
        let stop = async {
            let _socket =
                tokio::time::timeout(std::time::Duration::from_secs(10), listener.accept())
                    .await
                    .unwrap()
                    .unwrap();
            cancel(&events);
        };
        let (result, ()) = tokio::join!(attempt.acquire(&release, &data, local_transfer), stop);
        assert!(matches!(result, Err(Failure::Interrupted)));
        assert!(attempt.canceled());
        assert_eq!(center.snapshot().1[0].state(), TaskState::Cancelled);
        assert!(!Cache::new(&release, &data).unwrap().ready().unwrap());
    });
    attempt.finish(Err(Failure::Interrupted));
    assert_eq!(events.room_snapshot().phase, Phase::Idle);
}

#[test]
fn a_sakura_guest_needs_no_helper_or_service_account() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let mut attempt = Attempt::begin(&events, false).unwrap();
    let request = Request::Join {
        invite: Invite::parse("guest.natfrp.io:25565", "").unwrap(),
        player: String::new(),
        source: None,
    };
    let prepared = events
        .runtime()
        .drive_owner_work(attempt.prepare_client(&request, None))
        .unwrap();
    assert!(prepared.is_none());
    assert!(events.download_center().snapshot().1.is_empty());
    attempt.finish(Ok(()));
}

#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn manual_terracotta_checks_the_bundled_runtime_without_downloading() {
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let mut attempt = Attempt::begin(&events, false).unwrap();
    let package = tempfile::tempdir().unwrap();
    let executable = package.path().join("terracotta.exe");
    let request = Request::Join {
        invite: Invite::parse("U/YNZE-U61D-2206-HXRG", "").unwrap(),
        player: String::new(),
        source: Some(executable.clone()),
    };
    let prepare = || {
        events
            .runtime()
            .drive_owner_work(attempt.prepare_client(&request, None))
    };
    let client = prepare().unwrap().unwrap();
    assert_eq!(client.executable, executable);
    assert!(client.runtime.is_none());
    std::fs::write(package.path().join("VCRUNTIME140.DLL"), b"unexpected").unwrap();
    assert!(matches!(prepare(), Err(Failure::Helper)));
    assert!(events.download_center().snapshot().1.is_empty());
    attempt.finish(Ok(()));
}

#[test]
fn terracotta_rejects_unexpected_archive_entries_and_truncated_data() {
    use flate2::{Compression, write::GzEncoder};
    for name in [
        "other.exe",
        "terracotta-0.4.2-windows-x86_64.exe",
        "VCRUNTIME140.DLL",
    ] {
        let gz = GzEncoder::new(Vec::new(), Compression::fast());
        let mut archive = tar::Builder::new(gz);
        let mut header = tar::Header::new_gnu();
        header.set_size(2);
        archive
            .append_data(&mut header, name, b"ok".as_slice())
            .unwrap();
        let bytes = archive.into_inner().unwrap().finish().unwrap();
        assert_eq!(terracotta_files(bytes.as_slice()), Err(Failure::Download));
    }
}
