// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::fs;
use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

fn write_lease_time(directory: &Path, time: SystemTime) -> io::Result<()> {
    fs::create_dir_all(directory)?;
    let lease = directory.join(LEASE_FILE);
    fs::write(&lease, b"")?;
    fs::OpenOptions::new()
        .write(true)
        .open(&lease)?
        .set_modified(time)?;
    Ok(())
}

#[test]
fn warm_cache_reuses_the_verified_bundle_without_rewriting_it() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let first = cached_lab_minecraft(&data)?;
    let expected = data
        .path(DataPath::Cache)
        .join(CACHE_DIRECTORY)
        .join(minecraft::archive_digest_hex()?);
    assert_eq!(first.root(), expected);
    minecraft::verify(first.root())?;
    let marker = expected.join("items/26.3.json");
    let modified = SystemTime::now() - Duration::from_secs(60);
    fs::OpenOptions::new()
        .write(true)
        .open(&marker)?
        .set_modified(modified)?;
    let second = cached_lab_minecraft(&data)?;
    assert_eq!(second.root(), expected);
    assert_eq!(fs::metadata(&marker)?.modified()?, modified);
    let directories = fs::read_dir(data.path(DataPath::Cache).join(CACHE_DIRECTORY))?
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .count();
    assert_eq!(directories, 1);
    Ok(())
}

#[test]
fn recent_digest_directories_are_kept_while_stale_staging_is_cleaned() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let bundle = cached_lab_minecraft(&data)?;
    let parent = data.path(DataPath::Cache).join(CACHE_DIRECTORY);
    let previous = parent.join("0".repeat(64));
    fs::create_dir_all(&previous)?;
    fs::write(previous.join("keep.txt"), b"still in use")?;
    let unrelated = parent.join("keep");
    fs::create_dir_all(&unrelated)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let recent_staging = parent.join(format!(".staging-{now}-recent"));
    fs::create_dir_all(&recent_staging)?;
    let stale_staging = parent.join(format!(".staging-{}-old", now.saturating_sub(25 * 60 * 60)));
    fs::create_dir_all(&stale_staging)?;
    cached_lab_minecraft(&data)?;
    assert_eq!(fs::read(previous.join("keep.txt"))?, b"still in use");
    assert!(unrelated.is_dir());
    assert!(recent_staging.is_dir());
    assert!(!stale_staging.exists());
    assert!(bundle.root().is_dir());
    Ok(())
}

#[test]
fn old_digest_directories_are_evicted_beyond_the_cache_bound() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let bundle = cached_lab_minecraft(&data)?;
    let parent = data.path(DataPath::Cache).join(CACHE_DIRECTORY);
    let recent = parent.join("1".repeat(64));
    let old = parent.join("2".repeat(64));
    write_lease_time(&recent, SystemTime::now() - Duration::from_secs(120))?;
    write_lease_time(&old, SystemTime::now() - Duration::from_secs(240))?;
    cached_lab_minecraft(&data)?;
    assert!(recent.is_dir());
    assert!(!old.exists());
    assert!(bundle.root().is_dir());
    Ok(())
}

#[test]
fn leased_digest_directories_are_not_evicted() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let _bundle = cached_lab_minecraft(&data)?;
    let parent = data.path(DataPath::Cache).join(CACHE_DIRECTORY);
    let leased = parent.join("3".repeat(64));
    let newer = parent.join("4".repeat(64));
    write_lease_time(&leased, SystemTime::now() - Duration::from_secs(300))?;
    write_lease_time(&newer, SystemTime::now() - Duration::from_secs(100))?;
    let lease = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(leased.join(LEASE_FILE))?;
    lease.try_lock_shared()?;
    cached_lab_minecraft(&data)?;
    assert!(leased.is_dir());
    assert!(newer.is_dir());
    drop(lease);
    cached_lab_minecraft(&data)?;
    assert!(!leased.exists());
    assert!(newer.is_dir());
    Ok(())
}

#[test]
fn a_busy_cache_lock_falls_back_to_scratch_until_released() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let parent = data.path(DataPath::Cache).join(CACHE_DIRECTORY);
    fs::create_dir_all(&parent)?;
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(parent.join(LOCK_FILE))?;
    lock.try_lock()?;
    let expected = parent.join(minecraft::archive_digest_hex()?);
    let scratch_root = {
        let bundle = cached_lab_minecraft_with_timeout(&data, Duration::from_millis(50))?;
        assert_ne!(bundle.root(), expected.as_path());
        minecraft::verify(bundle.root())?;
        bundle.root().to_path_buf()
    };
    assert!(!scratch_root.exists());
    drop(lock);
    let cached = cached_lab_minecraft(&data)?;
    assert_eq!(cached.root(), expected);
    Ok(())
}

fn open_cache_lock(parent: &Path) -> io::Result<fs::File> {
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(parent.join(LOCK_FILE))
}

#[test]
fn a_shared_cache_lock_does_not_block_a_warm_cache_hit() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let first = cached_lab_minecraft(&data)?;
    let parent = data.path(DataPath::Cache).join(CACHE_DIRECTORY);
    let verifying = open_cache_lock(&parent)?;
    verifying.try_lock_shared()?;
    let second = cached_lab_minecraft_with_timeout(&data, Duration::from_millis(50))?;
    assert_eq!(second.root(), first.root());
    Ok(())
}

#[test]
fn a_briefly_held_exclusive_lock_is_waited_out() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = Arc::new(DataDir::isolated(root.path())?);
    let first = cached_lab_minecraft(&data)?;
    let parent = data.path(DataPath::Cache).join(CACHE_DIRECTORY);
    let updating = open_cache_lock(&parent)?;
    updating.try_lock()?;
    let (sender, receiver) = mpsc::channel();
    let waiter = {
        let data = Arc::clone(&data);
        thread::spawn(move || {
            let bundle = cached_lab_minecraft_with_timeout(&data, Duration::from_secs(5));
            sender
                .send(bundle.map(|bundle| bundle.root().to_path_buf()))
                .expect("receiver dropped");
        })
    };
    assert!(matches!(
        receiver.recv_timeout(Duration::from_millis(300)),
        Err(mpsc::RecvTimeoutError::Timeout)
    ));
    drop(updating);
    let second_root = receiver
        .recv_timeout(Duration::from_secs(5))
        .expect("waiter did not finish after the lock was released")?;
    waiter.join().expect("waiter panicked");
    assert_eq!(second_root, first.root());
    Ok(())
}

#[test]
fn revalidation_under_the_exclusive_lock_reuses_a_repaired_bundle() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = Arc::new(DataDir::isolated(root.path())?);
    let first = cached_lab_minecraft(&data)?;
    let marker = first.root().join("items/26.3.json");
    let original = fs::read(&marker)?;
    fs::write(&marker, b"[]")?;
    let parent = data.path(DataPath::Cache).join(CACHE_DIRECTORY);
    let updating = open_cache_lock(&parent)?;
    updating.try_lock_shared()?;
    let (sender, receiver) = mpsc::channel();
    let waiter = {
        let data = Arc::clone(&data);
        thread::spawn(move || {
            let bundle = cached_lab_minecraft_with_timeout(&data, Duration::from_secs(5));
            sender
                .send(bundle.map(|bundle| bundle.root().to_path_buf()))
                .expect("receiver dropped");
        })
    };
    assert!(matches!(
        receiver.recv_timeout(Duration::from_millis(300)),
        Err(mpsc::RecvTimeoutError::Timeout)
    ));
    fs::write(&marker, &original)?;
    let modified = SystemTime::now() - Duration::from_secs(60);
    fs::OpenOptions::new()
        .write(true)
        .open(&marker)?
        .set_modified(modified)?;
    drop(updating);
    let bundle_root = receiver
        .recv_timeout(Duration::from_secs(5))
        .expect("waiter did not finish after the lock was released")?;
    waiter.join().expect("waiter panicked");
    assert_eq!(bundle_root, first.root());
    assert_eq!(fs::metadata(&marker)?.modified()?, modified);
    Ok(())
}

#[test]
fn concurrent_cache_access_yields_verified_bundles() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = Arc::new(DataDir::isolated(root.path())?);
    let expected = data
        .path(DataPath::Cache)
        .join(CACHE_DIRECTORY)
        .join(minecraft::archive_digest_hex()?);
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let data = Arc::clone(&data);
            thread::spawn(move || -> io::Result<PathBuf> {
                let bundle = cached_lab_minecraft(&data)?;
                minecraft::verify(bundle.root())?;
                Ok(bundle.root().to_path_buf())
            })
        })
        .collect();
    let roots = handles
        .into_iter()
        .map(|handle| handle.join().expect("thread panicked"))
        .collect::<io::Result<Vec<_>>>()?;
    assert!(roots.iter().all(|root| root == &expected));
    assert!(expected.is_dir());
    let cached = cached_lab_minecraft(&data)?;
    assert_eq!(cached.root(), expected);
    Ok(())
}

#[test]
fn a_missing_or_modified_file_is_rebuilt_before_use() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let bundle = cached_lab_minecraft(&data)?;
    let potions = bundle.root().join("vanilla/potions.json");
    let original = fs::read(&potions)?;
    fs::remove_file(&potions)?;
    let rebuilt = cached_lab_minecraft(&data)?;
    assert_eq!(rebuilt.root(), bundle.root());
    assert_eq!(fs::read(&potions)?, original);

    fs::write(&potions, b"[]")?;
    let rebuilt = cached_lab_minecraft(&data)?;
    assert_eq!(fs::read(&potions)?, original);
    minecraft::verify(rebuilt.root())?;
    Ok(())
}

#[test]
fn a_blocked_cache_falls_back_to_removable_scratch() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let cache = data.path(DataPath::Cache);
    fs::create_dir_all(cache)?;
    let blocked = cache.join(CACHE_DIRECTORY);
    fs::write(&blocked, b"unrelated")?;
    let scratch_root = {
        let bundle = cached_lab_minecraft(&data)?;
        assert_ne!(bundle.root(), blocked.as_path());
        minecraft::verify(bundle.root())?;
        bundle.root().to_path_buf()
    };
    assert_eq!(fs::read(&blocked)?, b"unrelated");
    assert!(!scratch_root.exists());
    Ok(())
}

#[test]
fn a_non_directory_cache_entry_is_left_intact() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let entry = data
        .path(DataPath::Cache)
        .join(CACHE_DIRECTORY)
        .join(minecraft::archive_digest_hex()?);
    fs::create_dir_all(entry.parent().expect("cache parent"))?;
    fs::write(&entry, b"unrelated")?;
    let bundle = cached_lab_minecraft(&data)?;
    assert_ne!(bundle.root(), entry.as_path());
    minecraft::verify(bundle.root())?;
    assert_eq!(fs::read(entry)?, b"unrelated");
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_symlinked_cache_parent_is_not_followed_or_cleaned() -> io::Result<()> {
    use std::os::unix::fs::symlink;

    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let external = tempfile::tempdir()?;
    let corrupt = external.path().join(minecraft::archive_digest_hex()?);
    fs::create_dir_all(&corrupt)?;
    fs::write(corrupt.join("keep.txt"), b"external")?;
    let cache = data.path(DataPath::Cache);
    fs::create_dir_all(cache)?;
    symlink(external.path(), cache.join(CACHE_DIRECTORY))?;
    let bundle = cached_lab_minecraft(&data)?;
    assert_ne!(bundle.root(), corrupt.as_path());
    minecraft::verify(bundle.root())?;
    assert_eq!(fs::read(corrupt.join("keep.txt"))?, b"external");
    Ok(())
}
