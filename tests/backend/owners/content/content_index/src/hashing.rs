// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::cell::Cell;

use axlauncher_mod_metadata::{murmurhash2, sha1};
use axlauncher_storage::ShareLinkPolicy;

use super::*;

#[test]
fn file_digest_and_fingerprints_match_the_slice_functions() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("example.jar");
    let bytes = b"a b\r c\nx\t\x00".repeat(CHUNK_SIZE / 2);
    fs::write(&path, &bytes).unwrap();
    let hashed = hash_file(&path, || false).unwrap();
    assert_eq!(hashed.sha1.as_str(), sha1(&bytes));
    assert_eq!(hashed.size, bytes.len() as u64);
    assert_eq!(hashed.filtered_length, fingerprint_length(&bytes));
    for length in [Some(hashed.filtered_length), None, Some(5)] {
        assert_eq!(
            fingerprint_file(&path, length, || false).unwrap(),
            murmurhash2(&bytes)
        );
    }
}

#[test]
fn an_in_progress_read_checks_for_cancellation_between_chunks() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("example.jar");
    fs::write(&path, vec![1; CHUNK_SIZE * 2]).unwrap();
    let checks = Cell::new(0);
    let result = hash_file(&path, || {
        checks.set(checks.get() + 1);
        checks.get() >= 4
    });
    assert!(matches!(result, Err(HashError::Canceled)));
}

#[test]
fn a_read_retries_once_after_the_file_changes() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("example.jar");
    fs::write(&path, b"abc").unwrap();
    let checks = Cell::new(0);
    let result = hash_file(&path, || {
        checks.set(checks.get() + 1);
        if checks.get() == 3 {
            fs::write(&path, b"abcd").unwrap();
        }
        false
    });
    let hashed = result.unwrap();
    assert_eq!(hashed.sha1.as_str(), sha1(b"abcd"));
    assert_eq!(hashed.size, 4);
}

#[test]
fn a_file_that_changes_in_both_attempts_is_unstable() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("example.jar");
    fs::write(&path, b"abc").unwrap();
    let checks = Cell::new(0);
    let result = hash_file(&path, || {
        checks.set(checks.get() + 1);
        match checks.get() {
            3 => fs::write(&path, b"abcd").unwrap(),
            6 => fs::write(&path, b"abcde").unwrap(),
            _ => (),
        }
        false
    });
    assert!(matches!(result, Err(HashError::Unstable)));
}

fn create_link(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(target, link).unwrap();
}

#[cfg(any(unix, windows))]
#[test]
fn a_wild_link_is_refused_before_hashing_follows_it() {
    let root = tempfile::tempdir().unwrap();
    let outside = root.path().join("outside.jar");
    fs::write(&outside, b"secret").unwrap();
    let link = root.path().join("mods").join("wild.jar");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    create_link(&outside, &link);
    let share = root.path().join(".axolotl").join("share");
    let policy = FollowPolicy::new(ShareLinkPolicy::new(Some(share), []));

    let refused = hash_file_with_policy(&link, Some(&policy), || false);
    assert!(matches!(
        refused,
        Err(HashError::Io(error)) if error.kind() == std::io::ErrorKind::PermissionDenied
    ));
    assert!(fingerprint_file_with_policy(&link, None, Some(&policy), || false).is_err());
}

#[cfg(any(unix, windows))]
#[test]
fn a_managed_link_is_hashed_through_its_shared_target() {
    let root = tempfile::tempdir().unwrap();
    let share = root.path().join(".axolotl").join("share");
    fs::create_dir_all(&share).unwrap();
    let target = share.join("mod.jar");
    fs::write(&target, b"managed").unwrap();
    let link = root.path().join("instance").join("mod.jar");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    create_link(&target, &link);
    let policy = FollowPolicy::new(ShareLinkPolicy::new(Some(share), []));

    let hashed = hash_file_with_policy(&link, Some(&policy), || false).unwrap();

    assert_eq!(hashed.sha1.as_str(), sha1(b"managed"));
}
