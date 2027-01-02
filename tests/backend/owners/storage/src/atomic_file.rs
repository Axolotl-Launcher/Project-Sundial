// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs;
use std::io::{self, Read, Write};

use super::*;

fn tempdir() -> tempfile::TempDir {
    tempfile::tempdir().expect("tempdir")
}

fn neighbours(destination: &Path) -> Vec<String> {
    let parent = destination.parent().expect("parent");
    let destination_name = destination
        .file_name()
        .expect("file name")
        .to_string_lossy();
    fs::read_dir(parent)
        .expect("read parent")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.as_str() != destination_name)
        .collect()
}

#[test]
fn a_committed_file_replaces_the_existing_destination() {
    let directory = tempdir();
    let destination = directory.path().join("settings.json");
    fs::write(&destination, b"old").expect("seed");

    let mut staging = AtomicFile::new(&destination).expect("staging");
    staging.file().write_all(b"new").expect("write");
    staging.commit(&destination).expect("commit");

    assert_eq!(fs::read(&destination).expect("read"), b"new");
}

#[test]
fn a_commit_leaves_the_destination_and_nothing_else() {
    let directory = tempdir();
    let destination = directory.path().join("settings.json");

    let mut staging = AtomicFile::new(&destination).expect("staging");
    staging.file().write_all(b"new").expect("write");
    staging.commit(&destination).expect("commit");

    assert!(neighbours(&destination).is_empty());
}

#[test]
fn destination_directory_handles_bare_names_and_explicit_parents() {
    let file = Path::new("design.json");
    let folder = Path::new("exports");
    assert_eq!(AtomicFile::destination_directory(file), Path::new("."));
    assert_eq!(
        AtomicFile::destination_directory(&folder.join(file)),
        folder
    );
}

#[test]
fn the_staging_file_lives_beside_the_destination() {
    let directory = tempdir();
    let destination = directory.path().join("settings.json");

    let staging = AtomicFile::new(&destination).expect("staging");

    assert_eq!(
        staging.0.path().parent().expect("staging parent"),
        directory.path()
    );
    assert!(!destination.exists());
}

#[test]
fn dropping_without_a_commit_leaves_the_destination_and_no_stray_file() {
    let directory = tempdir();
    let destination = directory.path().join("settings.json");
    fs::write(&destination, b"old").expect("seed");

    {
        let mut staging = AtomicFile::new(&destination).expect("staging");
        staging.file().write_all(b"unfinished").expect("write");
    }

    assert_eq!(fs::read(&destination).expect("read"), b"old");
    assert!(neighbours(&destination).is_empty());
}

#[test]
fn staging_creates_a_missing_parent_directory() {
    let directory = tempdir();
    let destination = directory
        .path()
        .join("nested")
        .join("deeper")
        .join("file.json");

    let mut staging = AtomicFile::new(&destination).expect("staging");
    staging.file().write_all(b"data").expect("write");
    staging.commit(&destination).expect("commit");

    assert_eq!(fs::read(&destination).expect("read"), b"data");
}

#[test]
fn a_rewound_staging_file_reads_from_its_first_byte() {
    let directory = tempdir();
    let destination = directory.path().join("file.bin");

    let mut staging = AtomicFile::new(&destination).expect("staging");
    staging.file().write_all(b"payload").expect("write");

    let mut read_back = Vec::new();
    staging
        .rewind()
        .expect("rewind")
        .read_to_end(&mut read_back)
        .expect("read");

    assert_eq!(read_back, b"payload");
    staging.commit(&destination).expect("commit");
    assert_eq!(fs::read(&destination).expect("read"), b"payload");
}
#[test]
fn interrupted_operations_are_retried_up_to_the_bound() {
    let mut attempts = 0_u32;
    let value = retry_interrupted(|| {
        attempts += 1;
        if attempts <= IO_RETRY_LIMIT {
            Err(io::Error::from(io::ErrorKind::Interrupted))
        } else {
            Ok("committed")
        }
    })
    .expect("an interrupted call succeeds once retried");
    assert_eq!(value, "committed");
    assert_eq!(attempts, IO_RETRY_LIMIT + 1);
}
#[test]
fn a_persistent_interrupt_is_reported_after_the_retry_bound() {
    let mut attempts = 0_u32;
    let error = retry_interrupted::<()>(|| {
        attempts += 1;
        Err(io::Error::from(io::ErrorKind::Interrupted))
    })
    .expect_err("the retry bound must end with the last error");
    assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    assert_eq!(attempts, IO_RETRY_LIMIT + 1);
}
#[test]
fn other_errors_are_not_retried() {
    let mut attempts = 0_u32;
    let error = retry_interrupted::<()>(|| {
        attempts += 1;
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    })
    .expect_err("permission errors are final");
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(attempts, 1);
}
#[test]
fn a_contended_replace_is_retried_until_it_succeeds() {
    let mut attempts = 0_u32;
    let value = retry_replace(|| {
        attempts += 1;
        if attempts <= IO_RETRY_LIMIT {
            Err(io::Error::from(io::ErrorKind::PermissionDenied))
        } else {
            Ok("replaced")
        }
    })
    .expect("a contended replace succeeds once the destination frees up");
    assert_eq!(value, "replaced");
    assert_eq!(attempts, IO_RETRY_LIMIT + 1);
}
#[test]
fn a_persistent_replace_denial_is_reported_after_the_retry_bound() {
    let mut attempts = 0_u32;
    let error = retry_replace::<()>(|| {
        attempts += 1;
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    })
    .expect_err("the retry bound must end with the last error");
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(attempts, IO_RETRY_LIMIT + 1);
}
#[test]
fn a_replace_failure_other_than_contention_is_not_retried() {
    let mut attempts = 0_u32;
    let error = retry_replace::<()>(|| {
        attempts += 1;
        Err(io::Error::from(io::ErrorKind::NotFound))
    })
    .expect_err("non-contention errors are final");
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
    assert_eq!(attempts, 1);
}
#[test]
fn a_durable_commit_replaces_the_destination_without_stray_files() {
    let directory = tempdir();
    let destination = directory.path().join("settings.json");
    fs::write(&destination, b"old").expect("seed");
    let mut staging = AtomicFile::new(&destination).expect("staging");
    staging.file().write_all(b"durable").expect("write");
    staging
        .commit_durable(&destination)
        .expect("durable commit");
    assert_eq!(fs::read(&destination).expect("read"), b"durable");
    assert!(neighbours(&destination).is_empty());
}
