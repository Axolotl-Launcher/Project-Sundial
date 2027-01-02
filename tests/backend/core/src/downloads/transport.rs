// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_download_spi::DownloadPurpose;

use super::*;

#[test]
fn room_transfers_follow_only_official_https_redirects() {
    let allowed = |raw: &str| helper_origin(&url::Url::parse(raw).unwrap());
    assert!(allowed("https://release-assets.githubusercontent.com/file"));
    assert!(allowed("https://foruda.gitee.com/file"));
    assert!(allowed("https://nya.globalslb.net/natfrp/client/frpc/test"));
    assert!(!allowed("http://github.com/file"));
    assert!(!allowed("https://github.com.example.net/file"));
    assert!(!allowed("https://user@github.com/file"));
    assert!(!allowed("https://github.com:8443/file"));
}

#[test]
fn dropping_a_transfer_waits_for_the_engine_to_release_its_request() {
    let (sender, result) = tokio::sync::oneshot::channel();
    let (drained, wait) = mpsc::channel();
    let promoted = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let worker = Arc::clone(&promoted);
    let engine = std::thread::spawn(move || {
        while !sender.is_closed() {
            std::thread::yield_now();
        }
        worker.store(true, std::sync::atomic::Ordering::Release);
        drop(drained);
    });
    drop(TransferReply {
        result,
        wait,
        gate: Arc::new(CommitGate::new()),
    });
    assert!(promoted.load(std::sync::atomic::Ordering::Acquire));
    engine.join().unwrap();
}

#[test]
fn abandoning_preparation_closes_the_commit_gate_and_bounds_the_wait() {
    let (_reply, result) = tokio::sync::oneshot::channel();
    let (_drained, wait) = mpsc::channel();
    let gate = Arc::new(CommitGate::new());
    let started = std::time::Instant::now();
    drop(TransferReply {
        result,
        wait,
        gate: Arc::clone(&gate),
    });
    assert!(
        started.elapsed() < std::time::Duration::from_secs(1),
        "an abandoned preparation must not hold install locks indefinitely"
    );
    assert!(!gate.is_committing());
    assert!(
        !gate.begin(),
        "an abandoned preparation must never begin its commit later"
    );
}

#[test]
fn dropping_a_committing_transfer_waits_for_the_engine_past_the_deadline() {
    let (_reply, result) = tokio::sync::oneshot::channel();
    let (drained, wait) = mpsc::channel();
    let gate = Arc::new(CommitGate::new());
    assert!(gate.begin());
    let (release, released) = mpsc::channel();
    let engine = std::thread::spawn(move || {
        let _ = released.recv();
        drop(drained);
    });
    let dropped_gate = Arc::clone(&gate);
    let dropper = std::thread::spawn(move || {
        drop(TransferReply {
            result,
            wait,
            gate: dropped_gate,
        });
    });
    std::thread::sleep(std::time::Duration::from_millis(150));
    assert!(
        !dropper.is_finished(),
        "a started commit must keep install locks held until the engine drains"
    );
    release.send(()).unwrap();
    engine.join().unwrap();
    dropper.join().unwrap();
    assert!(gate.is_committing());
}

#[tokio::test]
async fn files_sharing_a_task_signal_leave_its_final_commit_available() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let source = format!("http://{}/file", listener.local_addr().unwrap());
    let server = tokio::spawn(serve_two_files(listener));
    let root = tempfile::tempdir().unwrap();
    let task = Cancellation::default();
    let downloads = Downloads::new(
        Route::Mirrors(MirrorSettings::default()),
        DesktopDrivers::desktop(),
    )
    .with_cancellation(task.clone());

    for name in ["first", "second"] {
        let destination = root.path().join(name);
        let job = DownloadJob {
            sources: &[&source],
            destination: &destination,
            sha1: None,
            sha1_alternatives: &[],
            size: Some(2),
            purpose: DownloadPurpose::Diagnostic { batch: false },
        };
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            downloads.download(job, None),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(std::fs::read(destination).unwrap(), b"ok");
        assert!(task.is_pending());
    }
    assert!(task.begin_commit());
    server.await.unwrap();
}

async fn serve_two_files(listener: tokio::net::TcpListener) {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    for _ in 0..2 {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = String::new();
        let mut lines = BufReader::new(&mut socket);
        while lines.read_line(&mut request).await.unwrap() != 0 && !request.ends_with("\r\n\r\n") {}
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .await
            .unwrap();
    }
}

#[test]
fn a_curseforge_route_adds_its_alternate_cdns_once() {
    let edge = "https://edge.forgecdn.net/files/1/2/test%20file.jar?token=abc";
    let media = "https://media.forgecdn.net/files/1/2/test%20file.jar?token=abc";
    let mediafilez = "https://mediafilez.forgecdn.net/files/1/2/test%20file.jar?token=abc";
    let job = DownloadJob {
        sources: &[edge, media],
        destination: std::path::Path::new("test.jar"),
        sha1: None,
        sha1_alternatives: &[],
        size: Some(3),
        purpose: DownloadPurpose::Diagnostic { batch: false },
    };
    assert_eq!(
        Route::pack(PackOrigins::CurseForge, &DesktopDrivers::desktop()).sources(&job),
        [edge, media, mediafilez]
    );
    assert_eq!(
        Route::Mirrors(MirrorSettings::default()).sources(&job),
        [edge, media]
    );
}

#[test]
fn routes_reuse_one_network_per_policy() {
    let builds = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = builds.clone();
    let drivers = DesktopDrivers::desktop().with_network(move |mirrors, dns| {
        counter.fetch_add(1, Ordering::Relaxed);
        ReqwestNetwork::desktop_with_mirrors(mirrors.clone(), dns)
            .map_err(|error| error.to_string())
    });
    let route = Route::Mirrors(MirrorSettings::default());
    route.network(&drivers).unwrap();
    route.network(&drivers).unwrap();
    assert_eq!(builds.load(Ordering::Relaxed), 1);
    drivers.configure_network(MirrorSettings::default(), DnsResolution::Doh);
    route.network(&drivers).unwrap();
    assert_eq!(builds.load(Ordering::Relaxed), 2);
    let pack = Route::pack(PackOrigins::Modrinth, &drivers);
    pack.network(&drivers).unwrap();
    pack.network(&drivers).unwrap();
    assert_eq!(builds.load(Ordering::Relaxed), 3);
    Route::RoomHelper.network(&drivers).unwrap();
    assert_eq!(builds.load(Ordering::Relaxed), 4);
}
