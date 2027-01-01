// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::RefCell;
use std::io::Write;

use axlauncher_download_spi::DownloadJob;
use axlauncher_network_spi::{
    ByteRange, DownloadEtag, DownloadRepresentation, DownloadResponse, FetchError, RangeRequest,
    ResponseRange,
};
use axlauncher_storage::{DataDir, PartialIdentity, ResumableStage};

use crate::retry_tests::{Body, PRIMARY, Script, paused, whole};
use crate::{DownloadEngine, DownloadPolicy};

const SIZE: u64 = 8 * 1024 * 1024;
const PREFIX: u64 = 4 * 1024 * 1024;
const ALTERNATE: &str = "https://alternate.invalid/artifact";

#[test]
fn verified_download_resumes_the_missing_intervals_from_shared_storage() {
    paused(async {
        let root = crate::test_tempfile::tempdir().unwrap();
        let destination = root.path().join("artifact");
        let data = DataDir::isolated(root.path()).unwrap();
        let bytes = vec![b'a'; SIZE as usize];
        let hash = seed_prefix(&destination, &data, &bytes);
        let requests = RefCell::new(Vec::new());
        let network = Script(|_: &str, range: Option<RangeRequest<'_>>| {
            let range = range.expect("resumed transfer uses ranges");
            requests.borrow_mut().push(range.interval);
            assert_eq!(range.if_range, None);
            let mut response = partial_response(
                range.interval,
                vec![b'a'; (range.interval.end - range.interval.start) as usize],
            );
            response.range.as_mut().unwrap().total = SIZE - 1;
            Ok(response)
        });
        let engine = DownloadEngine::new(DownloadPolicy::default());
        engine.initialize_storage(data);
        let job = DownloadJob {
            sha1: Some(&hash),
            ..job(&destination, &[PRIMARY], SIZE)
        };
        engine.download(&network, job).await.unwrap();
        let requests = requests.into_inner();
        assert!(!requests.is_empty());
        assert!(requests.iter().all(|range| range.start >= PREFIX));
        assert_eq!(engine.stats().resumed_bytes, PREFIX);
        assert_eq!(std::fs::read(destination).unwrap(), bytes);
    });
}

#[test]
fn trusted_partial_bytes_are_reused_after_switching_sources() {
    paused(async {
        let root = crate::test_tempfile::tempdir().unwrap();
        let destination = root.path().join("artifact");
        let data = DataDir::isolated(root.path()).unwrap();
        let bytes = vec![b'a'; SIZE as usize];
        let hash = seed_prefix(&destination, &data, &bytes);
        let requests = RefCell::new(Vec::new());
        let network = Script(|url: &str, range: Option<RangeRequest<'_>>| {
            (url != PRIMARY)
                .then_some(())
                .ok_or_else(|| FetchError::Retryable("primary unavailable".into()))?;
            let range = range.expect("alternate resumes with ranges");
            requests.borrow_mut().push((url.to_owned(), range.interval));
            Ok(partial_response(
                range.interval,
                vec![b'a'; (range.interval.end - range.interval.start) as usize],
            ))
        });
        let engine = DownloadEngine::default();
        engine.initialize_storage(data);
        let sources = [PRIMARY, ALTERNATE];
        let job = DownloadJob {
            sha1: Some(&hash),
            ..job(&destination, &sources, SIZE)
        };
        engine.download(&network, job).await.unwrap();
        let requests = requests.into_inner();
        assert!(!requests.is_empty());
        assert!(
            requests
                .iter()
                .all(|(url, range)| url == ALTERNATE && range.start >= PREFIX)
        );
        assert_eq!(std::fs::read(destination).unwrap(), bytes);
    });
}

#[test]
fn a_changed_etag_resource_discards_unverified_partial_bytes() {
    for (resource, tag) in [
        (PRIMARY, br#""old""#.as_slice()),
        (ALTERNATE, br#""v2""#.as_slice()),
    ] {
        changed_identity(resource, tag);
    }
}
fn changed_identity(resource: &str, tag: &[u8]) {
    paused(async {
        let root = crate::test_tempfile::tempdir().unwrap();
        let destination = root.path().join("artifact");
        let data = DataDir::isolated(root.path()).unwrap();
        let old = PartialIdentity::validated(SIZE, resource, tag).unwrap();
        let mut partial = ResumableStage::open(&data, &destination, old)
            .unwrap()
            .unwrap();
        partial
            .file()
            .write_all(&vec![b'x'; PREFIX as usize])
            .unwrap();
        partial.record(&[[0, PREFIX]]).unwrap();
        drop(partial);
        let requests = RefCell::new(Vec::new());
        let network = Script(|_: &str, request: Option<RangeRequest<'_>>| {
            let request = request.expect("validator probe and range requests");
            assert_eq!(
                request.if_range,
                (request.interval.end > 1).then_some(br#""v2""#.as_slice())
            );
            requests.borrow_mut().push(request.interval);
            let mut response = partial_response(
                request.interval,
                vec![b'a'; (request.interval.end - request.interval.start) as usize],
            );
            response.representation = Some(DownloadRepresentation {
                resource: PRIMARY.into(),
                etag: Some(DownloadEtag::Strong(bytes::Bytes::from_static(b"\"v2\""))),
            });
            Ok(response)
        });
        let engine = DownloadEngine::default();
        engine.initialize_storage(data);
        let job = DownloadJob {
            sha1: None,
            ..job(&destination, &[PRIMARY], SIZE)
        };
        engine.download(&network, job).await.unwrap();
        let requests = requests.into_inner();
        assert_eq!(requests[0], ByteRange { start: 0, end: 1 });
        assert!(
            requests
                .iter()
                .any(|range| range.start == 0 && range.end > 1)
        );
        assert_eq!(
            std::fs::read(destination).unwrap(),
            vec![b'a'; SIZE as usize]
        );
    });
}

fn seed_prefix(destination: &std::path::Path, data: &DataDir, bytes: &[u8]) -> String {
    let hash = sha1_smol::Sha1::from(bytes).digest().to_string();
    let identity = PartialIdentity::digest(SIZE, "sha1", &hash).unwrap();
    let mut partial = ResumableStage::open(data, destination, identity)
        .unwrap()
        .unwrap();
    partial.file().write_all(&bytes[..PREFIX as usize]).unwrap();
    partial.record(&[[0, PREFIX]]).unwrap();
    drop(partial);

    hash
}
fn partial_response(interval: ByteRange, bytes: Vec<u8>) -> DownloadResponse<Body> {
    let mut response = whole(bytes, false);
    response.range = Some(ResponseRange {
        interval,
        total: SIZE,
    });
    response
}

use crate::{DownloadProtocol, retry_tests::job};
use axlauncher_network_spi::{DownloadBody, DownloadObservation, Network};
use axlauncher_storage::{DataPath, ManagedFile};
use std::{
    cell::Cell,
    num::NonZeroUsize,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

#[derive(Default)]
struct Origin {
    integrity: Cell<usize>,
    whole: Cell<usize>,
    ranges: RefCell<Vec<ByteRange>>,
}
impl Network for Origin {
    async fn fetch(&self, _: &str) -> Result<Vec<u8>, FetchError> {
        unreachable!()
    }
    fn observe_download(&self, _: &str, sample: DownloadObservation) {
        if matches!(sample, DownloadObservation::IntegrityMismatch) {
            self.integrity.set(self.integrity.get() + 1);
        }
    }
    async fn open_download(
        &self,
        _: &str,
        _: DownloadProtocol,
        request: Option<RangeRequest<'_>>,
    ) -> Result<DownloadResponse<impl DownloadBody>, FetchError> {
        let Some(request) = request else {
            self.whole.set(self.whole.get() + 1);
            return Ok(whole(vec![b'a'; SIZE as usize], false));
        };
        let interval = request.interval;
        self.ranges.borrow_mut().push(interval);
        Ok(partial_response(
            interval,
            vec![b'a'; (interval.end - interval.start) as usize],
        ))
    }
}
fn single(data: &DataDir) -> DownloadEngine {
    let engine = DownloadEngine::new(DownloadPolicy {
        connections_per_file: NonZeroUsize::MIN,
        ..DownloadPolicy::default()
    });
    engine.initialize_storage(data.clone());
    engine
}
fn digest() -> String {
    sha1_smol::Sha1::from(vec![b'a'; SIZE as usize])
        .digest()
        .to_string()
}

#[tokio::test]
async fn corrupt_reused_bytes_cause_one_clean_download_without_origin_penalty() {
    let root = crate::test_tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let path = root.path().join("artifact");
    let hash = digest();
    let mut file = ResumableStage::open(
        &data,
        &path,
        PartialIdentity::digest(SIZE, "sha1", &hash).unwrap(),
    )
    .unwrap()
    .unwrap();
    file.file().write_all(b"bad").unwrap();
    file.record(&[[0, 3]]).unwrap();
    drop(file);
    let origin = Origin::default();
    let request = DownloadJob {
        sha1: Some(&hash),
        ..job(&path, &[PRIMARY], SIZE)
    };
    single(&data).download(&origin, request).await.unwrap();
    assert_eq!(origin.integrity.get(), 0);
    assert_eq!(origin.whole.get(), 1);
    assert_eq!(origin.ranges.borrow()[0].start, 3);
    assert_eq!(std::fs::read(path).unwrap(), vec![b'a'; SIZE as usize]);
    assert_eq!(
        std::fs::read(data.path(DataPath::PartialDownloads)).unwrap(),
        b"[]"
    );
}

#[tokio::test]
async fn cancellation_flushes_sub_checkpoint_writes_then_another_source_fills_only_the_gap() {
    let root = crate::test_tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let path = root.path().join("artifact");
    let hash = digest();
    let request = DownloadJob {
        sha1: Some(&hash),
        ..job(&path, &[PRIMARY], SIZE)
    };
    let written = Arc::new(AtomicU64::new(0));
    let cancelled = first_write(&written);
    let result = single(&data)
        .download_cancellable(
            &Origin::default(),
            request,
            None,
            cancelled,
            || panic!("cancelled"),
            &written,
        )
        .await;
    assert!(matches!(
        result,
        Err(axlauncher_download_spi::DownloadFailure::Cancelled)
    ));
    let part = ManagedFile::PartialDownload(path.file_name().unwrap()).path(root.path());
    assert!(part.exists() && !path.exists());
    let offset = written.load(Ordering::Relaxed);
    assert!((1..PREFIX).contains(&offset));
    let engine = single(&data);
    let origin = Origin::default();
    engine
        .download(
            &origin,
            DownloadJob {
                sources: &[ALTERNATE],
                ..request
            },
        )
        .await
        .unwrap();
    assert_eq!(engine.stats().resumed_bytes, offset);
    assert_eq!(
        origin.ranges.into_inner(),
        [ByteRange {
            start: offset,
            end: SIZE
        }]
    );
    assert!(!part.exists());
    assert_eq!(std::fs::read(path).unwrap(), vec![b'a'; SIZE as usize]);
}

#[tokio::test]
async fn denied_promotion_keeps_verified_stage_for_a_network_free_restart() {
    let root = crate::test_tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let path = root.path().join("artifact");
    let hash = digest();
    let request = DownloadJob {
        sha1: Some(&hash),
        ..job(&path, &[PRIMARY], SIZE)
    };
    let origin = Origin::default();
    let result = single(&data)
        .download_cancellable(
            &origin,
            request,
            None,
            std::future::pending(),
            || false,
            &Arc::default(),
        )
        .await;
    assert!(matches!(
        result,
        Err(axlauncher_download_spi::DownloadFailure::Cancelled)
    ));
    assert!(!path.exists());
    let engine = single(&data);
    engine.download(&origin, request).await.unwrap();
    assert_eq!(engine.stats().resumed_bytes, SIZE);
    assert_eq!(engine.stats().bytes_received, 0);
    assert!(path.exists());
}

#[tokio::test]
async fn small_and_unvalidated_transfers_use_temporary_staging() {
    let root = crate::test_tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let path = root.path().join("artifact");
    let engine = single(&data);
    let hash = sha1_smol::Sha1::from("abc").digest().to_string();
    let network =
        Script(|_: &str, _: Option<RangeRequest<'_>>| Ok(whole(b"abc".as_slice(), false)));
    engine
        .download(
            &network,
            DownloadJob {
                sha1: Some(&hash),
                ..job(&path, &[PRIMARY], 3)
            },
        )
        .await
        .unwrap();
    let origin = Origin::default();
    engine
        .download(&origin, job(&path, &[PRIMARY], SIZE))
        .await
        .unwrap();
    assert_eq!(origin.whole.get(), 1);
    assert!(!data.path(DataPath::PartialDownloads).exists());
}

async fn first_write(written: &AtomicU64) {
    while written.load(Ordering::Relaxed) == 0 {
        tokio::task::yield_now().await;
    }
}

#[path = "resume_scenarios/recovery.rs"]
mod recovery;
