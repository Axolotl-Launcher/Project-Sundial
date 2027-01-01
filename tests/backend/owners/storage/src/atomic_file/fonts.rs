// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn unpack<'a>(faces: &'a [&[u8]]) -> impl Fn(&mut [&mut dyn Write]) -> io::Result<()> + 'a {
    move |outputs| {
        assert_eq!(faces.len(), outputs.len());
        for (bytes, writer) in faces.iter().zip(outputs) {
            writer.write_all(bytes)?;
        }
        Ok(())
    }
}

fn miss(_: &mut [&mut dyn Write]) -> io::Result<()> {
    Err(io::Error::other("unexpected unpack"))
}

fn load(data: &DataDir, faces: &[&[u8]]) -> io::Result<Vec<Vec<u8>>> {
    let hashes = faces.iter().map(|face| digest(face)).collect::<Vec<_>>();
    cached_fonts(Some(data), &hashes, unpack(faces))?.collect()
}

fn identity(path: &Path) -> io::Result<(u64, std::time::SystemTime)> {
    let metadata = File::from_std(fs::File::open(path)?).metadata()?;
    Ok((metadata.ino(), fs::metadata(path)?.modified()?))
}

#[test]
fn warm_start_keeps_file_ids_and_times_and_an_update_replaces_the_same_slots() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let dir = data.path(DataPath::Cache).join("fonts");
    let first = dir.join("0.ttf");
    let last = dir.join("1.ttf");
    let faces: [&[u8]; 2] = [b"regular", b"bold"];
    let hashes = faces.map(digest);
    assert_eq!(load(&data, &faces)?, faces);
    let before = [identity(&first)?, identity(&last)?];
    let mut pending = cached_fonts(Some(&data), &hashes, miss)?;
    assert_eq!(pending.next().unwrap()?, faces[0]);
    assert_eq!([identity(&first)?, identity(&last)?], before);
    #[cfg(windows)]
    assert!(fs::OpenOptions::new().write(true).open(&last).is_err());
    let next: [&[u8]; 2] = [b"updated", b"new-bold"];
    assert_eq!(load(&data, &next)?, next);
    assert_eq!(pending.next().unwrap()?, faces[1]);
    drop(pending);
    assert_ne!(identity(&last)?.0, before[1].0);
    assert_eq!(fs::read(&last)?, next[1]);
    assert_eq!(load(&data, &faces)?, faces);
    assert_eq!(fs::read_dir(dir)?.count(), 2);
    Ok(())
}

#[test]
fn a_missing_modified_or_oversized_face_is_rebuilt_once_before_use() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let slot = data.path(DataPath::Cache).join("fonts/1.ttf");
    let faces: [&[u8]; 2] = [b"regular", b"bold"];
    let hashes = faces.map(digest);
    let calls = AtomicUsize::new(0);
    let decode = |outputs: &mut [&mut dyn Write]| {
        calls.fetch_add(1, Ordering::Relaxed);
        unpack(&faces)(outputs)
    };
    for expected in 1..=4 {
        match expected {
            2 => fs::write(&slot, b"fake")?,
            3 => fs::remove_file(&slot)?,
            4 => fs::File::create(&slot)?.set_len(MAX_FACE_BYTES + 1)?,
            _ => {}
        }
        let actual = cached_fonts(Some(&data), &hashes, decode)?.collect::<io::Result<Vec<_>>>()?;
        assert_eq!(actual, faces);
        assert_eq!(fs::read(&slot)?, b"bold");
        assert_eq!(calls.load(Ordering::Relaxed), expected);
    }
    Ok(())
}

#[test]
fn a_corrupt_later_weight_is_only_read_and_repaired_when_requested() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let expected: [&[u8]; 2] = [b"regular", b"bold"];
    let hashes = expected.map(digest);
    load(&data, &expected)?;
    let last = data.path(DataPath::Cache).join("fonts/1.ttf");
    fs::write(&last, b"fake")?;
    let mut faces = cached_fonts(Some(&data), &hashes, unpack(&expected))?;
    assert_eq!(faces.next().unwrap()?, b"regular");
    assert_eq!(fs::read(&last)?, b"fake");
    assert_eq!(faces.next().unwrap()?, b"bold");
    assert_eq!(fs::read(&last)?, b"bold");
    assert!(faces.next().is_none());
    Ok(())
}

#[test]
fn incomplete_or_invalid_bundles_never_publish_a_prefix() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    load(&data, &[b"old", b"other"])?;
    let dir = open_cache(data.path(DataPath::Cache))?;
    let hashes = [digest(b"new"), digest(b"bold")];
    let interrupted = |outputs: &mut [&mut dyn Write]| {
        outputs[0].write_all(b"new")?;
        Err(io::Error::from(io::ErrorKind::StorageFull))
    };
    assert!(publish(&dir, &hashes, &interrupted).is_err());
    assert!(publish(&dir, &hashes, &unpack(&[b"new", b"wrong"])).is_err());
    assert!(bundled_face(0, &hashes, &unpack(&[b"new", b"wrong"])).is_err());
    assert_eq!(dir.read("0.ttf")?, b"old");
    assert_eq!(dir.read("1.ttf")?, b"other");
    assert_eq!(dir.entries()?.count(), 2);
    Ok(())
}

#[test]
fn fallback_decodes_only_on_demand_and_drops_unrequested_weights() -> io::Result<()> {
    let faces: [&[u8]; 3] = [b"light", b"regular", b"bold"];
    let hashes = faces.map(digest);
    let calls = AtomicUsize::new(0);
    let mut weights = cached_fonts(None, &hashes, |writers| {
        calls.fetch_add(1, Ordering::Relaxed);
        unpack(&faces)(writers)
    })?;
    assert_eq!(weights.next().unwrap()?, faces[0]);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert_eq!(weights.next().unwrap()?, faces[1]);
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    drop(weights);
    assert_eq!(calls.load(Ordering::Relaxed), 2);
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
    assert_eq!(load(&data, &[b"font"])?[0], b"font");
    assert_eq!(fs::read(path)?, b"unrelated");
    Ok(())
}

#[test]
fn failed_publication_keeps_the_in_memory_faces() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let slot = data.path(DataPath::Cache).join("fonts/0.ttf");
    fs::create_dir_all(&slot)?;
    assert_eq!(load(&data, &[b"font"])?[0], b"font");
    assert!(slot.is_dir());
    Ok(())
}

#[test]
fn a_linked_slot_is_neither_consumed_nor_replaced_on_a_partial_miss() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let other = root.path().join("unrelated");
    let dir = data.path(DataPath::Cache).join("fonts");
    fs::create_dir_all(&dir)?;
    let slot = dir.join("1.ttf");
    fs::write(&other, b"external")?;
    fs::hard_link(&other, &slot)?;
    let expected: [&[u8]; 2] = [b"regular", b"bold"];
    assert_eq!(load(&data, &expected)?, expected);
    assert!(!dir.join("0.ttf").exists());
    assert_eq!(identity(&slot)?, identity(&other)?);
    assert_eq!(fs::read(&other)?, b"external");
    Ok(())
}

#[test]
fn redirected_cache_directories_cannot_publish_outside_the_data_root() -> io::Result<()> {
    let external = tempfile::tempdir()?;
    for leaf in ["cache", "cache/fonts"] {
        let root = tempfile::tempdir()?;
        let data = DataDir::isolated(root.path())?;
        let link = root.path().join(leaf);
        fs::create_dir_all(link.parent().unwrap())?;
        #[cfg(windows)]
        junction::create(external.path(), &link)?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(external.path(), &link)?;
        assert_eq!(load(&data, &[b"font"])?[0], b"font");
        assert_eq!(fs::read_dir(external.path())?.count(), 0);
    }
    Ok(())
}

#[test]
fn concurrent_publications_only_return_the_requested_weights() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let data = DataDir::isolated(root.path())?;
    let ready = std::sync::Barrier::new(2);
    let publish = |faces: [&[u8]; 2]| {
        ready.wait();
        assert_eq!(load(&data, &faces).unwrap(), faces);
    };
    std::thread::scope(|scope| {
        scope.spawn(|| publish([b"abc", b"def"]));
        scope.spawn(|| publish([b"xyz", b"uvw"]));
    });
    Ok(())
}
