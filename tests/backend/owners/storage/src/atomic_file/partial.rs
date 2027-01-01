// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only
use super::*;
use std::io::Write;
fn identity() -> PartialIdentity {
    PartialIdentity::digest(12, "sha1", &"a".repeat(40)).unwrap()
}
fn open_stage(data: &DataDir, path: &Path) -> ResumableStage {
    ResumableStage::open(data, path, identity())
        .unwrap()
        .unwrap()
}
fn entries(data: &DataDir) -> Vec<Entry> {
    serde_json::from_slice(&fs::read(data.path(DataPath::PartialDownloads)).unwrap()).unwrap()
}
#[test]
fn locked_checkpoint_resumes_and_promotes_only_after_complete_coverage() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let path = root.path().join("file");
    let mut part = open_stage(&data, &path);
    assert_eq!(part.file().metadata().unwrap().len(), 12);
    assert!(
        ResumableStage::open(&data, &path, identity())
            .unwrap()
            .is_none()
    );
    part.file().write_all(b"hello").unwrap();
    part.record(&[[0, 5]]).unwrap();
    assert!(part.record(&[[0, 5], [4, 7]]).is_err());
    assert!(part.commit(&path).is_err());
    let mut part = open_stage(&data, &path);
    assert_eq!(part.intervals(), [[0, 5]]);
    part.file().seek(SeekFrom::Start(5)).unwrap();
    part.file().write_all(b" world!").unwrap();
    part.record(&[[0, 12]]).unwrap();
    part.commit(&path).unwrap();
    assert_eq!(fs::read(path).unwrap(), b"hello world!");
    assert!(entries(&data).is_empty());
}
#[test]
fn damaged_journal_restarts_and_strong_etag_identity_hides_signed_query() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let path = root.path().join("file");
    let validator = PartialIdentity::validated(
        12,
        "https://cdn.invalid/file?signature=secret",
        b"\"strong\"",
    )
    .unwrap();
    let mut part = ResumableStage::open(&data, &path, validator.clone())
        .unwrap()
        .unwrap();
    part.record(&[[0, 4]]).unwrap();
    drop(part);
    let paths = Paths::new(&path).unwrap();
    assert!(
        !fs::read_to_string(&paths.journal)
            .unwrap()
            .contains("secret")
    );
    assert_eq!(
        ResumableStage::open(&data, &path, validator)
            .unwrap()
            .unwrap()
            .intervals(),
        [[0, 4]]
    );
    fs::write(paths.journal, b"corrupt").unwrap();
    assert!(open_stage(&data, &path).intervals().is_empty());
}
#[test]
fn sweep_evicts_oldest_and_prunes_missing_files() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let a = root.path().join("a");
    let b = root.path().join("b");
    drop(open_stage(&data, &a));
    drop(open_stage(&data, &b));
    registry(&data, |items| {
        items[0].updated = 1;
        items[1].updated = 2;
        Ok(())
    })
    .unwrap();
    assert_eq!(
        sweep_partial_downloads(
            &data,
            PartialPolicy {
                max_age: Duration::from_secs(u64::MAX),
                max_bytes: 12
            }
        )
        .unwrap(),
        12
    );
    assert_eq!(entries(&data).len(), 1);
}

#[test]
fn malformed_registry_is_rebuilt_under_the_document_lock() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    sweep_partial_downloads(&data, PartialPolicy::default()).unwrap();
    fs::write(data.path(DataPath::PartialDownloads), b"{").unwrap();
    let path = root.path().join("file");
    let stage = open_stage(&data, &path);
    assert_eq!(entries(&data)[0].path, path);
    stage.discard().unwrap();
    assert!(entries(&data).is_empty());
}

#[test]
fn journal_failure_does_not_block_a_fully_written_file() {
    let root = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(root.path()).unwrap();
    let path = root.path().join("file");
    let mut stage = open_stage(&data, &path);
    let journal = Paths::new(&path).unwrap().journal;
    fs::remove_file(&journal).unwrap();
    fs::create_dir(&journal).unwrap();
    stage.file().write_all(b"hello world!").unwrap();
    stage.record(&[[0, 12]]).unwrap();
    stage.commit(&path).unwrap();
    assert_eq!(fs::read(path).unwrap(), b"hello world!");
    assert!(entries(&data).is_empty());
}
