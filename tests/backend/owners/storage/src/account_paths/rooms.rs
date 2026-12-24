// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn digest(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

#[test]
fn helpers_are_addressed_only_by_lowercase_sha256() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    for invalid in [
        String::new(),
        "1".repeat(63),
        "A".repeat(64),
        "z".repeat(64),
        format!("../{}", "a".repeat(61)),
    ] {
        assert!(HelperCache::new(&data, &invalid).is_err());
    }
    let helper = HelperCache::new(&data, &digest(b"helper"))?;
    assert!(helper.executable().starts_with(data.path(DataPath::Cache)));
    assert!(!helper.cached()?);
    helper.publish(b"helper")?;
    assert!(helper.cached()?);
    assert!(helper.publish(b"different").is_err());
    assert_eq!(fs::read(helper.executable())?, b"helper");
    let other = HelperCache::new(&data, &digest(b"other"))?;
    assert!(!other.cached()?);
    let (first, file) = helper.scratch()?;
    let (second, other_file) = helper.scratch()?;
    assert_ne!(first.path(), second.path());
    assert_eq!(file.parent(), Some(first.path()));
    assert_ne!(file, other_file);
    assert!(first.path().starts_with(data.path(DataPath::Temp)));
    Ok(())
}

#[test]
fn staging_checks_the_helper_and_the_runtime_again_after_a_cache_hit() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    let lease = Lease::terracotta(&AccountPaths::for_data(&data)?)?;
    let image_hash = digest(b"image");
    let runtime_hash = digest(b"runtime");
    let image = HelperCache::new(&data, &image_hash)?;
    let runtime = HelperCache::new(&data, &runtime_hash)?;
    image.publish(b"image")?;
    runtime.publish(b"runtime")?;
    assert!(image.cached()? && runtime.cached()?);

    fs::write(image.executable(), b"replaced")?;
    assert!(!image.cached()?);
    assert!(lease.stage(image.executable(), &image_hash).is_err());
    image.publish(b"image")?;
    let files = lease.stage(image.executable(), &image_hash)?;
    assert_eq!(fs::read(files.executable())?, b"image");
    let dll = files.directory().join("VCRUNTIME140.DLL");
    fs::write(runtime.executable(), b"replaced")?;
    assert!(
        files
            .stage_runtime(runtime.executable(), &runtime_hash)
            .is_err()
    );
    assert!(!dll.try_exists()?);
    runtime.publish(b"runtime")?;
    files.stage_runtime(runtime.executable(), &runtime_hash)?;
    assert_eq!(fs::read(&dll)?, b"runtime");
    assert!(
        files
            .stage_runtime(runtime.executable(), &runtime_hash)
            .is_err()
    );
    drop(files);
    assert!(!dll.try_exists()?);
    assert!(image.cached()? && runtime.cached()?);
    Ok(())
}

#[test]
fn an_adjacent_runtime_is_rechecked_before_copying_into_a_private_session() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    let lease = Lease::terracotta(&AccountPaths::for_data(&data)?)?;
    let package = tempfile::tempdir()?;
    let exe = package.path().join("terracotta.exe");
    let dll = package.path().join("VCRUNTIME140.DLL");
    let hash = digest(b"runtime");
    fs::write(&exe, b"image")?;
    assert!(HelperFiles::adjacent_runtime(&exe, &hash)?.is_none());
    fs::create_dir(&dll)?;
    assert!(HelperFiles::adjacent_runtime(&exe, &hash).is_err());
    fs::remove_dir(&dll)?;
    fs::write(&dll, b"runtime")?;
    let source = HelperFiles::adjacent_runtime(&exe, &hash)?.unwrap();
    assert_eq!(source, dll);

    let files = lease.stage(&exe, &digest(b"image"))?;
    let staged = files.directory().join("VCRUNTIME140.DLL");
    fs::write(&dll, b"changed")?;
    assert!(files.stage_runtime(&source, &hash).is_err());
    assert!(!staged.try_exists()?);
    fs::write(&dll, b"runtime")?;
    files.stage_runtime(&source, &hash)?;
    assert_eq!(fs::read(&staged)?, b"runtime");
    drop(files);
    assert!(!staged.try_exists()?);
    assert_eq!(fs::read(&dll)?, b"runtime");
    Ok(())
}

#[cfg(unix)]
#[test]
fn adjacent_runtime_rejects_links_even_if_the_target_is_pinned() -> io::Result<()> {
    let package = tempfile::tempdir()?;
    let outside = tempfile::tempdir()?;
    let target = outside.path().join("runtime");
    fs::write(&target, b"runtime")?;
    std::os::unix::fs::symlink(target, package.path().join("VCRUNTIME140.DLL"))?;
    let exe = package.path().join("terracotta.exe");
    assert!(HelperFiles::adjacent_runtime(&exe, &digest(b"runtime")).is_err());
    Ok(())
}

#[test]
fn a_directory_in_the_helper_slot_is_left_intact() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let helper = HelperCache::new(&data, &digest(b"helper"))?;
    fs::create_dir_all(helper.executable())?;
    assert!(helper.cached().is_err());
    assert!(helper.publish(b"helper").is_err());
    assert!(helper.executable().is_dir());
    Ok(())
}

#[cfg(unix)]
#[test]
fn cache_links_do_not_redirect_helper_reads_or_writes() -> io::Result<()> {
    use std::os::unix::fs::symlink;
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let helper = HelperCache::new(&data, &digest(b"helper"))?;
    let outside = tempfile::tempdir()?;
    let target = outside.path().join("file");
    fs::write(&target, b"helper")?;
    let directory = helper.executable().parent().unwrap();
    fs::create_dir_all(directory)?;
    symlink(&target, helper.executable())?;
    assert!(helper.cached().is_err());
    assert!(helper.publish(b"helper").is_err());
    assert!(helper.executable().is_symlink());
    fs::remove_file(helper.executable())?;
    fs::remove_dir(directory)?;
    symlink(outside.path(), directory)?;
    assert!(helper.cached().is_err());
    assert!(helper.publish(b"helper").is_err());
    assert_eq!(fs::read_dir(outside.path())?.count(), 1);
    Ok(())
}
