// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::time::Duration;

use axlauncher_download_spi::{DownloadFailure, DownloadJob, DownloadPurpose, FileDownloader};
use axlauncher_event::{BusConfig, EventBus};
use axlauncher_state::SourcePreference;
use tokio::io::AsyncReadExt;

use super::*;

fn options() -> DownloadOptions {
    DownloadOptions::from_preferences(
        SourcePreference::Auto,
        SourcePreference::Auto,
        SourcePreference::Auto,
        SourcePreference::Auto,
    )
}

#[tokio::test]
async fn cancelling_a_task_stops_a_stage_download_and_settles_the_pipeline() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (connected, connected_rx) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut byte = [0_u8; 1];
        socket.read_exact(&mut byte).await.unwrap();
        connected.send(()).unwrap();
        let _hold = socket;
        tokio::time::sleep(Duration::from_secs(30)).await;
    });
    let bus = EventBus::new(BusConfig::default()).unwrap();
    let runtime = crate::desktop::DesktopRuntime::new(&tokio::runtime::Handle::current());
    let drivers = crate::desktop::composition::DesktopDrivers::desktop();
    let center = DownloadCenter::new(bus, &runtime, drivers);
    let owner = center
        .begin(
            DownloadTaskKind::CatalogFile,
            "Stalled",
            &[StageKind::ContentFiles],
        )
        .unwrap();
    let task_id = owner.id();
    let downloader = owner
        .stages()
        .stage(StageKind::ContentFiles)
        .downloader(&options());
    let root = tempfile::tempdir().unwrap();
    let destination = root.path().join("stalled.bin");
    let source = format!("http://{address}/stalled");
    let transfer = tokio::spawn(async move {
        let job = DownloadJob {
            sources: &[source.as_str()],
            destination: &destination,
            sha1: None,
            sha1_alternatives: &[],
            size: None,
            purpose: DownloadPurpose::Diagnostic { batch: false },
        };
        downloader.download(job, None).await
    });
    connected_rx.await.unwrap();
    assert!(center.cancel(task_id));
    let failure = tokio::time::timeout(Duration::from_secs(5), transfer)
        .await
        .expect("cancelling the task must settle the in-flight stage transfer")
        .unwrap()
        .unwrap_err();
    assert!(matches!(failure, DownloadFailure::Cancelled));
    owner.finish(TaskOutcome::Cancelled);
    let (_, tasks) = center.snapshot();
    let task = tasks.iter().find(|task| task.id() == task_id).unwrap();
    assert_eq!(task.state(), TaskState::Cancelled);
    assert!(!task.cancellable());
    assert!(!task.cancelling());
    assert!(task.stages().iter().all(|stage| matches!(
        stage.state(),
        StageState::Done | StageState::Skipped | StageState::Failed
    )));
    server.abort();
}

#[tokio::test]
async fn artwork_stays_with_the_right_task_after_completion() {
    use crate::desktop::downloads::TaskArtwork;
    let bus = EventBus::new(BusConfig::default()).unwrap();
    let runtime = crate::desktop::DesktopRuntime::new(&tokio::runtime::Handle::current());
    let drivers = crate::desktop::composition::DesktopDrivers::desktop();
    let center = DownloadCenter::new(bus, &runtime, drivers);
    let task = || {
        center
            .begin(
                DownloadTaskKind::Modpack,
                "Same name",
                &[StageKind::PackArchive],
            )
            .unwrap()
    };
    let first = task();
    let other = task();
    let id = first.id();
    let stages = first.stages();
    let before = center.snapshot();
    stages.set_artwork(TaskArtwork {
        item_names: vec!["One、A".into(), "Two".into(), "Three…".into()],
        cover: Some("cover".into()),
        icons: vec!["icon".into()],
        ..Default::default()
    });
    assert!(center.snapshot().0 > before.0);
    assert!(before.1.iter().all(|item| item.artwork().icons.is_empty()));
    first.finish(TaskOutcome::Completed);
    stages.set_artwork(TaskArtwork::default());
    let tasks = center.snapshot().1;
    let task = tasks.iter().find(|t| t.id() == id).unwrap();
    let art = task.artwork();
    assert_eq!(art.item_label(", ").as_deref(), Some("One、A, Two, Three…"));
    assert_eq!(art.item_label("、").as_deref(), Some("One、A、Two、Three…"));
    assert_eq!(art.cover.as_deref(), Some("cover"));
    assert_eq!(art.icons, ["icon"]);
    assert!(
        tasks
            .iter()
            .find(|t| t.id() == other.id())
            .unwrap()
            .artwork()
            .icons
            .is_empty()
    );
}
