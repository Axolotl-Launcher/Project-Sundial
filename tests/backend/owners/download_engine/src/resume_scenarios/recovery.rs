// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_download_spi::DownloadPurpose;

fn tagged_response(request: RangeRequest<'_>, tag: bool) -> DownloadResponse<Body> {
    let interval = request.interval;
    let mut response = partial_response(
        interval,
        vec![b'a'; (interval.end - interval.start) as usize],
    );
    response.representation = Some(DownloadRepresentation {
        resource: PRIMARY.into(),
        etag: tag.then(|| DownloadEtag::Strong(bytes::Bytes::from_static(br#""version""#))),
    });
    response
}

#[tokio::test]
async fn a_missing_etag_on_a_resumed_range_requires_a_clean_file() {
    let root = crate::test_tempfile::tempdir().unwrap();
    let path = root.path().join("file");
    let data = DataDir::isolated(root.path()).unwrap();
    let id = PartialIdentity::validated(SIZE, PRIMARY, br#""version""#).unwrap();
    let mut stage = ResumableStage::open(&data, &path, id).unwrap().unwrap();
    stage
        .file()
        .write_all(&vec![b'x'; PREFIX as usize])
        .unwrap();
    stage.record(&[[0, PREFIX]]).unwrap();
    drop(stage);
    let requests = RefCell::new(Vec::new());
    let network = Script(|_: &str, request: Option<RangeRequest<'_>>| {
        requests
            .borrow_mut()
            .push(request.map(|r| r.interval.start));
        Ok(missing_tag_response(request))
    });
    single(&data)
        .download(&network, job(&path, &[PRIMARY], SIZE))
        .await
        .unwrap();
    assert_eq!(requests.take(), [Some(0), Some(PREFIX), None]);
    assert_eq!(std::fs::read(path).unwrap(), vec![b'b'; SIZE as usize]);
}

#[tokio::test]
async fn a_root_change_during_the_probe_only_affects_later_jobs() {
    let root = crate::test_tempfile::tempdir().unwrap();
    let old = DataDir::isolated(root.path().join("old")).unwrap();
    let new = DataDir::isolated(root.path().join("new")).unwrap();
    let engine = single(&old);
    let network = Script(|_: &str, request: Option<RangeRequest<'_>>| {
        let request = request.unwrap();
        engine.initialize_storage(new.clone());
        Ok(tagged_response(request, true))
    });
    for name in ["first", "second"] {
        let path = root.path().join(name);
        engine
            .download(&network, job(&path, &[PRIMARY], SIZE))
            .await
            .unwrap();
        assert!(old.path(DataPath::PartialDownloads).exists());
        assert_eq!(
            new.path(DataPath::PartialDownloads).exists(),
            name == "second"
        );
    }
}

#[tokio::test]
async fn a_small_unknown_size_uses_one_probe_and_one_whole_request() {
    let root = crate::test_tempfile::tempdir().unwrap();
    let path = root.path().join("file");
    let data = DataDir::isolated(root.path()).unwrap();
    let requests = RefCell::new(Vec::new());
    let network = Script(|_: &str, request: Option<RangeRequest<'_>>| {
        requests.borrow_mut().push(request.map(|r| r.interval));
        Ok(small_response(request))
    });
    let engine = DownloadEngine::default();
    engine.initialize_storage(data);
    let request = DownloadJob {
        size: None,
        purpose: DownloadPurpose::LoaderInstaller,
        ..job(&path, &[PRIMARY], 3)
    };
    engine.download(&network, request).await.unwrap();
    assert_eq!(
        requests.take(),
        [Some(ByteRange { start: 0, end: 1 }), None]
    );
    assert_eq!(std::fs::read(path).unwrap(), b"abc");
}

#[tokio::test]
async fn a_blocked_registry_falls_back_to_verified_temporary_staging() {
    let root = crate::test_tempfile::tempdir().unwrap();
    let path = root.path().join("file");
    let data = DataDir::isolated(root.path()).unwrap();
    std::fs::create_dir_all(data.path(DataPath::PartialDownloads)).unwrap();
    let hash = digest();
    let request = DownloadJob {
        sha1: Some(&hash),
        ..job(&path, &[PRIMARY], SIZE)
    };
    single(&data)
        .download(&Origin::default(), request)
        .await
        .unwrap();
    assert_eq!(std::fs::read(path).unwrap(), vec![b'a'; SIZE as usize]);
    assert!(data.path(DataPath::PartialDownloads).is_dir());
}

#[tokio::test]
async fn an_invalid_resume_digest_cannot_bypass_final_verification() {
    let root = crate::test_tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let path = root.path().join("file");
    let request = DownloadJob {
        sha1: Some("invalid"),
        ..job(&path, &[PRIMARY], SIZE)
    };
    let engine = single(&data);
    let error = engine
        .download(&Origin::default(), request)
        .await
        .unwrap_err();
    assert!(error.contains("SHA-1 mismatch"), "{error}");
    assert!(!path.exists());
    assert!(!data.path(DataPath::PartialDownloads).exists());
}

fn missing_tag_response(request: Option<RangeRequest<'_>>) -> DownloadResponse<Body> {
    let Some(request) = request else {
        return whole(vec![b'b'; SIZE as usize], false);
    };
    let probe = request.interval.end == 1;
    assert_eq!(
        request.if_range,
        (!probe).then_some(br#""version""#.as_slice())
    );
    tagged_response(request, probe)
}

fn small_response(request: Option<RangeRequest<'_>>) -> DownloadResponse<Body> {
    let Some(request) = request else {
        return whole(b"abc".as_slice(), false);
    };
    let mut response = whole(b"a".as_slice(), false);
    response.range = Some(ResponseRange {
        interval: request.interval,
        total: 3,
    });
    response
}
