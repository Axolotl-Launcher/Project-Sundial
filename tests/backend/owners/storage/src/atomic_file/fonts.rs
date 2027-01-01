// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::fs;

fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

#[test]
fn warm_start_skips_unpacking_and_a_new_bundle_replaces_the_same_slots() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let faces = vec![b"regular".to_vec(), b"bold".to_vec()];
    let hashes = [digest(&faces[0]), digest(&faces[1])];
    let miss = || Err(io::Error::other("unexpected unpack"));
    assert_eq!(cached_fonts(&data, &hashes, || Ok(faces.clone()))?, faces);
    assert_eq!(cached_fonts(&data, &hashes, miss)?, faces);

    let next = vec![b"updated".to_vec(), b"bold".to_vec()];
    let hashes = [digest(&next[0]), digest(&next[1])];
    assert_eq!(cached_fonts(&data, &hashes, || Ok(next.clone()))?, next);
    assert_eq!(cached_fonts(&data, &hashes, miss)?, next);
    assert_eq!(
        fs::read_dir(data.path(DataPath::Cache).join("fonts"))?.count(),
        2
    );
    Ok(())
}

#[test]
fn a_missing_or_modified_face_is_rebuilt_before_use() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let slot = data.path(DataPath::Cache).join("fonts/1.ttf");
    let hashes = [digest(b"regular"), digest(b"bold")];
    let unpack = || Ok(vec![b"regular".to_vec(), b"bold".to_vec()]);
    cached_fonts(&data, &hashes, unpack)?;
    fs::write(&slot, b"fake")?;
    assert_eq!(cached_fonts(&data, &hashes, unpack)?[1], b"bold");
    assert_eq!(fs::read(&slot)?, b"bold");
    fs::remove_file(&slot)?;
    cached_fonts(&data, &hashes, unpack)?;
    assert_eq!(fs::read(slot)?, b"bold");
    Ok(())
}

#[test]
fn a_file_in_place_of_the_font_cache_is_left_intact() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let cache = data.path(DataPath::Cache);
    fs::create_dir_all(cache)?;
    let path = cache.join("fonts");
    fs::write(&path, b"unrelated")?;
    let fonts = cached_fonts(&data, &[digest(b"font")], || Ok(vec![b"font".to_vec()]))?;
    assert_eq!(fonts[0], b"font");
    assert_eq!(fs::read(path)?, b"unrelated");
    Ok(())
}

#[test]
fn failed_publication_keeps_the_in_memory_faces() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let slot = data.path(DataPath::Cache).join("fonts/0.ttf");
    fs::create_dir_all(&slot)?;
    let fonts = cached_fonts(&data, &[digest(b"font")], || Ok(vec![b"font".to_vec()]))?;
    assert_eq!(fonts[0], b"font");
    assert!(slot.is_dir());
    Ok(())
}
