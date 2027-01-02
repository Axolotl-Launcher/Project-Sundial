// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "axlauncher-storage-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("temp directory");
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(unix)]
#[test]
fn console_output_refuses_a_redirected_logs_directory() {
    let instance = TempDir::new();
    let other = TempDir::new();
    std::os::unix::fs::symlink(&other.0, instance.0.join("logs")).unwrap();
    assert!(open_instance_console_log(&instance.0).is_err());
    assert_eq!(fs::read_dir(&other.0).unwrap().count(), 0);
}

#[test]
fn write_atomic_replaces_the_target_and_leaves_no_temporary() {
    let directory = TempDir::new();
    let target = directory.0.join("settings.json");
    fs::write(&target, b"old").expect("seed");

    write_atomic(&target, b"new").expect("write");

    assert_eq!(fs::read(&target).expect("read"), b"new");
    assert!(!directory.0.join("settings.json.tmp").exists());
}

#[test]
fn write_atomic_creates_missing_parents() {
    let directory = TempDir::new();
    let target = directory.0.join("nested").join("file.json");

    write_atomic(&target, b"data").expect("write");

    assert_eq!(fs::read(&target).expect("read"), b"data");
}

fn run_concurrent_writer(target: &Path, index: u8) {
    let payload = vec![index; 4096];
    for _ in 0..16 {
        write_atomic(target, &payload).expect("concurrent write");
    }
}
#[test]
fn concurrent_atomic_writes_never_collide_on_a_temporary_file() {
    let directory = TempDir::new();
    let target = directory.0.join("settings.json");
    let writers: Vec<_> = (0..8_u8)
        .map(|index| {
            let target = target.clone();
            std::thread::spawn(move || run_concurrent_writer(&target, index))
        })
        .collect();
    for writer in writers {
        writer.join().expect("writer thread");
    }
    let final_bytes = fs::read(&target).expect("read");
    assert_eq!(final_bytes.len(), 4096);
    assert!(final_bytes.iter().all(|&byte| byte == final_bytes[0]));
    let leftovers: Vec<_> = fs::read_dir(&directory.0)
        .expect("read directory")
        .map(|entry| entry.expect("entry").file_name())
        .filter(|name| name != "settings.json")
        .collect();
    assert!(leftovers.is_empty(), "stray files: {leftovers:?}");
}

#[test]
fn an_asset_object_lives_under_its_two_character_prefix() {
    let layout = GameDir::new("root/meta", GameLayout::Axolotl);

    assert_eq!(
        layout.asset_object("ab12").expect("hash with a prefix"),
        Path::new("root/meta/assets/objects/ab/ab12")
    );
    assert_eq!(layout.asset_object("a"), None);
}

#[test]
fn each_version_keeps_its_own_natives_and_game_files() {
    let layout = GameDir::new("root/meta", GameLayout::Axolotl);

    assert_eq!(
        layout.version_path("1.20.1", VersionPath::Document),
        Path::new("root/meta/versions/1.20.1/1.20.1.json")
    );
    assert_eq!(
        layout.natives("1.20.1").unwrap(),
        Path::new("root/meta/natives/1.20.1")
    );
    assert_ne!(
        layout.natives("1.20.1").unwrap(),
        layout.natives("1.20.2").unwrap()
    );
}

#[test]
fn a_virtual_asset_tree_is_named_after_its_index() {
    let layout = GameDir::new("root/meta", GameLayout::Axolotl);

    assert_eq!(
        layout.asset_path(AssetPath::Virtual("legacy")),
        Path::new("root/meta/assets/virtual/legacy")
    );
}

#[test]
fn profiles_and_runtime_files_use_the_managed_layout() {
    let root = TempDir::new();
    let layout = DataDir::isolated(&root.0).unwrap();
    let game = layout.game();
    assert_eq!(
        layout.path(DataPath::Profiles),
        root.0.join(".axolotl/profiles")
    );
    assert_eq!(
        game.version_path("client.xml", VersionPath::LogConfig),
        root.0.join(".axolotl/meta/log_configs/client.xml")
    );
}

#[test]
fn classifier_archives_use_the_shared_cache_only_with_a_usable_hash() {
    let root = TempDir::new();
    let layout = DataDir::isolated(&root.0).unwrap();
    let game = layout.game();
    let hash = "0123456789012345678901234567890123456789";
    let relative = Path::new("org/example/native.jar");
    let maven_path = game.libraries().join(relative);
    assert_eq!(
        game.native_classifier_archive(relative, Some(hash)),
        layout
            .path(DataPath::Workspace)
            .join("meta/minecraft-natives")
            .join(format!("{hash}.jar"))
    );
    assert_eq!(
        game.native_classifier_archive(relative, Some("../escape")),
        maven_path
    );
    assert_eq!(game.native_classifier_archive(relative, None), maven_path);
    let isolated = GameDir::new(
        ManagedFile::InstanceRuntime.path(layout.path(DataPath::Profiles)),
        GameLayout::Axolotl,
    );
    assert_eq!(
        isolated.native_classifier_archive(relative, Some(hash)),
        isolated.libraries().join(relative)
    );
}

#[test]
fn simultaneous_launches_share_the_game_lock_and_exclude_installation() {
    let root = TempDir::new();
    let game = GameDir::new(root.0.join("game"), GameLayout::Axolotl);
    let first = game.lock(GameAccess::Launch).unwrap();
    let second = game.lock(GameAccess::Launch).unwrap();
    let busy = game.lock(GameAccess::Install).unwrap_err();
    assert_eq!(io::Error::from(busy).kind(), io::ErrorKind::WouldBlock);
    drop(first);
    assert!(game.lock(GameAccess::Install).is_err());
    drop(second);
    let install = game.lock(GameAccess::Install).unwrap();
    assert!(game.lock(GameAccess::Launch).is_err());
    drop(install);
    assert!(game.lock(GameAccess::Launch).is_ok());
}

#[test]
fn locking_a_missing_profile_does_not_recreate_its_directory() {
    let root = TempDir::new();
    let instance = root.0.join("missing");
    let error = DirectoryDocument::Profile.lock(&instance).unwrap_err();
    assert_eq!(io::Error::from(error).kind(), io::ErrorKind::NotFound);
    assert!(!instance.exists());
}

#[test]
fn profile_locks_serialize_one_instance_without_blocking_its_neighbors() {
    let root = TempDir::new();
    let first = root.0.join("first");
    let second = root.0.join("second");
    fs::create_dir(&first).unwrap();
    fs::create_dir(&second).unwrap();
    let held = DirectoryDocument::Profile.lock(&first).unwrap();
    let lock = fs::read_dir(&root.0)
        .unwrap()
        .map(Result::unwrap)
        .find(|entry| entry.file_type().unwrap().is_file())
        .unwrap();
    let first_lock = fs::File::open(lock.path()).unwrap();
    assert!(matches!(
        first_lock.try_lock(),
        Err(fs::TryLockError::WouldBlock)
    ));

    let (send, receive) = std::sync::mpsc::channel();
    let writer = std::thread::spawn(move || send.send(DirectoryDocument::Profile.lock(&second)));
    let locked = receive.recv_timeout(std::time::Duration::from_secs(5));
    drop(held);
    writer.join().unwrap().unwrap();
    let _second_lock = locked
        .expect("the neighbor must lock before release")
        .unwrap();
}

#[test]
fn selected_bytes_cover_exactly_the_requested_range_and_reject_a_short_read() {
    let directory = TempDir::new();
    let path = directory.0.join("selected.jar");
    fs::write(&path, b"abcde").unwrap();
    let mut file = open_selected_file(&path).unwrap();
    let mut output = Vec::new();
    let digest = copy_selected_bytes(&mut file, &mut output, 3, || false).unwrap();
    assert_eq!(output, b"abc");
    assert_eq!(
        hex::encode(digest),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let error = copy_selected_bytes(&mut file, io::sink(), 3, || false).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
}

#[test]
fn selected_bytes_stop_between_chunks_when_cancelled() {
    let directory = TempDir::new();
    let path = directory.0.join("cancel.jar");
    let bytes = vec![7; 1 << 20];
    fs::write(&path, &bytes).unwrap();
    let mut file = open_selected_file(&path).unwrap();
    let mut output = Vec::new();
    let started = std::cell::Cell::new(false);
    let error = copy_selected_bytes(
        &mut file,
        &mut output,
        u64::try_from(bytes.len()).unwrap(),
        || started.replace(true),
    )
    .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    assert!(!output.is_empty() && output.len() < bytes.len());
    assert_eq!(output, bytes[..output.len()]);
}

struct InterruptedOnce(bool);

impl io::Read for InterruptedOnce {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if !self.0 {
            self.0 = true;
            return Err(io::ErrorKind::Interrupted.into());
        }
        b"abc".as_slice().read(buffer)
    }
}

#[test]
fn selected_bytes_retry_interrupted_reads_but_respect_cancellation() {
    let mut bytes = Vec::new();
    let digest = copy_selected_bytes(InterruptedOnce(false), &mut bytes, 3, || false).unwrap();
    assert_eq!(bytes, b"abc");
    assert_eq!(
        hex::encode(digest),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );

    let cancelled = std::cell::Cell::new(false);
    bytes.clear();
    let error = copy_selected_bytes(InterruptedOnce(false), &mut bytes, 3, || {
        cancelled.replace(true)
    })
    .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    assert!(bytes.is_empty());
}
