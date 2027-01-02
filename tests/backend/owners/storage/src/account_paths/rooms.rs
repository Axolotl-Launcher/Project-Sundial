// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn digest(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

#[test]
fn the_public_certificate_must_belong_to_this_node_and_session() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    let lease = Lease::sakura(&AccountPaths::for_data(&data)?)?;
    let source = root.path().join("client.exe");
    fs::write(&source, b"helper")?;
    let stage = || lease.stage(&source, &digest(b"helper"));
    let first = stage()?;
    let second = stage()?;
    let host = "node.natfrp.io";
    assert!(first.sakura_certificate(host)?.is_none());
    let path = first.directory().join("node.natfrp.io.crt");
    fs::write(&path, b"public certificate")?;
    assert_eq!(
        first.sakura_certificate(host)?.unwrap(),
        b"public certificate"
    );
    assert!(second.sakura_certificate(host)?.is_none());
    assert!(first.sakura_certificate("other.natfrp.io")?.is_none());
    for invalid in [
        "",
        "..",
        "../node.io",
        r"..\node.io",
        "name.io:stream",
        "node..io",
    ] {
        assert_eq!(
            first.sakura_certificate(invalid).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
    }
    fs::write(&path, vec![0; MAX_CERTIFICATE + 1])?;
    assert_eq!(
        first.sakura_certificate(host).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    fs::remove_file(&path)?;
    fs::create_dir(&path)?;
    assert!(first.sakura_certificate(host).is_err());
    #[cfg(unix)]
    {
        fs::remove_dir(&path)?;
        std::os::unix::fs::symlink(&source, &path)?;
        assert!(first.sakura_certificate(host).is_err());
    }
    Ok(())
}

#[test]
fn sakura_sessions_use_a_fixed_verified_executable() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    for invalid in [
        String::new(),
        "1".repeat(63),
        "A".repeat(64),
        "z".repeat(64),
        format!("../{}", "a".repeat(61)),
    ] {
        assert!(HelperCache::sakura(&data, &invalid).is_err());
    }
    let helper = HelperCache::sakura(&data, &digest(b"helper"))?;
    let paths = AccountPaths::for_data(&data)?;
    assert_eq!(
        helper.executable(),
        data.path(DataPath::DefaultWorkspace)
            .join("multiplayer/sakurafrp/frpc.exe")
    );
    assert!(!helper.cached()?);
    helper.publish(b"helper")?;
    assert!(helper.cached()?);
    assert!(helper.publish(b"different").is_err());
    assert_eq!(fs::read(helper.executable())?, b"helper");
    let other = HelperCache::sakura(&data, &digest(b"other"))?;
    assert!(!other.cached()?);
    let lease = Lease::sakura(&paths)?;
    let stage = || lease.stage(helper.executable(), &digest(b"helper"));
    let first = stage()?;
    let second = stage()?;
    assert_ne!(first.directory(), second.directory());
    assert_eq!(first.executable(), second.executable());
    drop((first, second));
    assert!(helper.cached()?);
    let (first, file) = helper.scratch()?;
    let (second, other_file) = helper.scratch()?;
    assert_ne!(first.path(), second.path());
    assert_eq!(file.parent(), Some(first.path()));
    assert_ne!(file, other_file);
    assert!(first.path().starts_with(data.path(DataPath::Temp)));
    Ok(())
}

#[test]
fn terracotta_reuses_verified_files_and_keeps_only_session_data_temporary() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    let paths = AccountPaths::for_data(&data)?;
    let image_hash = digest(b"image");
    let runtime_hash = digest(b"runtime");
    let cache = data.path(DataPath::Cache).join("room-helpers");
    fs::create_dir_all(&cache)?;
    fs::write(cache.join(&image_hash), b"image")?;
    fs::write(cache.join(&runtime_hash), b"runtime")?;
    let (image, runtime) = HelperCache::terracotta(&data, &image_hash, &runtime_hash)?;
    let install = data
        .path(DataPath::DefaultWorkspace)
        .join("multiplayer/terracotta");
    assert_eq!(image.executable(), install.join("terracotta.exe"));
    assert_eq!(runtime.executable(), install.join("VCRUNTIME140.DLL"));
    assert!(image.cached()? && runtime.cached()?);
    let lease = Lease::terracotta(&paths)?;
    let start = || -> io::Result<HelperFiles> {
        let files = lease.stage(image.executable(), &image_hash)?;
        files.stage_runtime(Some(runtime.executable()), &runtime_hash)?;
        Ok(files)
    };
    let first = start()?;
    fs::write(first.port_file(), b"first")?;
    let dir = first.directory().to_owned();
    drop(first);
    assert!(!dir.try_exists()?);
    let second = start()?;
    assert_eq!(second.executable(), image.executable());
    assert_ne!(second.directory(), dir);
    assert!(!second.port_file().try_exists()?);
    drop(second);
    fs::write(image.executable(), b"replaced")?;
    assert!(start().is_err());
    image.publish(b"image")?;
    fs::write(runtime.executable(), b"replaced")?;
    assert!(start().is_err());
    runtime.publish(b"runtime")?;
    assert!(start().is_ok());
    Ok(())
}

#[test]
fn an_adjacent_runtime_is_rechecked_before_copying_into_the_installation() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    let paths = AccountPaths::for_data(&data)?;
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

    let lease = Lease::terracotta(&paths)?;
    let install = || {
        lease
            .stage(&exe, &digest(b"image"))?
            .stage_runtime(Some(&source), &hash)
    };
    let staged = data
        .path(DataPath::DefaultWorkspace)
        .join("multiplayer/terracotta/VCRUNTIME140.DLL");
    fs::write(&dll, b"changed")?;
    assert!(install().is_err());
    assert!(!staged.try_exists()?);
    fs::write(&dll, b"runtime")?;
    install()?;
    assert_eq!(fs::read(&staged)?, b"runtime");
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

#[cfg(windows)]
#[test]
fn easytier_resolves_to_the_same_images_after_session_cleanup() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    let paths = AccountPaths::for_data(&data)?;
    let source = root.path().join("client.exe");
    fs::write(&source, b"helper")?;
    let hash = digest(b"image");
    let images = [(5, hash.as_str()); 3];
    let fixed = data
        .path(DataPath::DefaultWorkspace)
        .join("multiplayer/terracotta/easytier/easytier-core.exe");
    let lease = Lease::terracotta(&paths)?;
    for pid in [42, 73] {
        let files = lease.stage(&source, &digest(b"helper"))?;
        assert!(!files.prepare_easytier(pid, &images)?);
        let unpack = files.directory().join(format!(
            "terracotta/2026-12-24-15-40-01-{pid}/embedded-easytier"
        ));
        fs::create_dir_all(&unpack)?;
        fs::write(unpack.join("easytier-core.exe"), b"image")?;
        fs::write(unpack.join("easytier-cli.exe"), b"image")?;
        assert!(!files.prepare_easytier(pid, &images)?);
        fs::write(unpack.join("Packet.dll"), b"wrong")?;
        assert!(files.prepare_easytier(pid, &images).is_err());
        fs::write(unpack.join("Packet.dll"), b"image")?;
        assert!(!files.prepare_easytier(pid + 1, &images)?);
        assert!(files.prepare_easytier(pid, &images)?);
        assert_eq!(
            unpack.join("easytier-core.exe").canonicalize()?,
            fixed.canonicalize()?
        );
        drop(files);
        assert!(!unpack.try_exists()?);
        assert_eq!(fs::read(&fixed)?, b"image");
    }
    Ok(())
}

#[test]
fn a_directory_in_the_helper_slot_is_left_intact() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    let helper = HelperCache::sakura(&data, &digest(b"helper"))?;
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
    let data = DataDir::isolated(root.path())?.with_isolated_accounts();
    let helper = HelperCache::sakura(&data, &digest(b"helper"))?;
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
