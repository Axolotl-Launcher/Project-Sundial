// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::path::Path;

#[test]
fn unpacking_writes_and_verifies_every_manifest_file() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    unpack_into(root.path())?;
    verify(root.path())?;
    for file in manifest()? {
        assert!(root.path().join(&file.path).is_file(), "{}", file.path);
    }
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(root.path().join("items/26.3.json"))?)?;
    assert_eq!(manifest["version"], "26.3");
    Ok(())
}

#[test]
fn modified_or_missing_files_fail_verification() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    unpack_into(root.path())?;
    fs::write(root.path().join("vanilla/potions.json"), b"[]")?;
    let error = verify(root.path()).expect_err("modified file must fail verification");
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);

    fs::remove_file(root.path().join("texture-atlas.json"))?;
    let error = verify(root.path()).expect_err("missing file must fail verification");
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
    Ok(())
}

#[test]
fn bundle_paths_must_stay_relative_inside_the_root() {
    assert_eq!(
        validated_path(Path::new("items/26.3.json")).expect("normal path"),
        "items/26.3.json"
    );
    for unsafe_path in [
        "../escape.json",
        "/absolute.json",
        "items/../../escape.json",
        "items\\26.3.json",
        "",
    ] {
        let error =
            validated_path(Path::new(unsafe_path)).expect_err("unsafe path must be rejected");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }
}

#[test]
fn digests_are_decoded_from_lowercase_hex() {
    let digest = decode_digest(&"ab".repeat(32)).expect("valid digest");
    assert!(digest.iter().all(|byte| *byte == 0xab));
    assert!(decode_digest("ab").is_none());
    assert!(decode_digest(&"zz".repeat(32)).is_none());
}

#[test]
fn verified_reads_reject_modified_or_unknown_paths() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    unpack_into(root.path())?;
    let bytes = read_verified(root.path(), "vanilla/potions.json")?;
    assert!(serde_json::from_slice::<Vec<String>>(&bytes).is_ok());
    fs::write(root.path().join("vanilla/potions.json"), b"[]")?;
    let modified = read_verified(root.path(), "vanilla/potions.json")
        .expect_err("modified file must fail verification");
    assert_eq!(modified.kind(), io::ErrorKind::InvalidData);
    let unknown = read_verified(root.path(), "vanilla/unknown.json")
        .expect_err("unknown path must be rejected");
    assert_eq!(unknown.kind(), io::ErrorKind::InvalidData);
    Ok(())
}

#[cfg(unix)]
#[test]
fn symlinked_directories_are_rejected() -> io::Result<()> {
    use std::os::unix::fs::symlink;

    let root = tempfile::tempdir()?;
    unpack_into(root.path())?;
    let external = tempfile::tempdir()?;
    fs::copy(
        root.path().join("items/26.3.json"),
        external.path().join("26.3.json"),
    )?;
    fs::remove_dir_all(root.path().join("items"))?;
    symlink(external.path(), root.path().join("items"))?;
    let error = read_verified(root.path(), "items/26.3.json")
        .expect_err("symlinked directory must be rejected");
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    Ok(())
}
