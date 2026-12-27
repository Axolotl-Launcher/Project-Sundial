// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::desktop::instance_discovery::discover_root;
use axlauncher_state::{MinecraftRoot, profile};
use axlauncher_storage::{DataDir, DataPath, ManagedFile};
use std::fs;

fn profile_folder(data: &DataDir, name: &str) -> PathBuf {
    let profile = profile::create(
        data.path(DataPath::Profiles),
        name,
        profile::Game::new("1.21.1"),
    )
    .unwrap();
    let folder = ManagedFile::InstanceScreenshots.path(&profile);
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn workspace(data: &DataDir) -> Gallery {
    collect(discover_root(data, &InstanceRoot::Workspace).instances)
}

#[test]
fn shared_versions_count_their_files_once_and_keep_both_filters() {
    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path().join("data")).unwrap();
    let root = temp.path().join("minecraft");
    for version in ["one", "two"] {
        let dir = root.join("versions").join(version);
        let sidecar = ManagedFile::MinecraftInstanceSettings.path(&dir);
        fs::create_dir_all(sidecar.parent().unwrap()).unwrap();
        fs::write(sidecar, r#"{"schema_version":1,"isolated":false}"#).unwrap();
        fs::write(
            dir.join(format!("{version}.json")),
            format!(r#"{{"id":"{version}"}}"#),
        )
        .unwrap();
    }
    let folder = ManagedFile::InstanceScreenshots.path(&root);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("sunrise.PNG"), b"image").unwrap();
    let tree = InstanceRoot::Minecraft(MinecraftRoot::new(root));
    let mut versions = discover_root(&data, &tree).instances;
    let gallery = collect(versions.clone());
    assert_eq!(gallery.screenshots.len(), 1);
    let photo = &gallery.screenshots[0];
    assert_eq!(photo.instances().count(), 2);
    versions.reverse();
    assert_eq!(collect(versions).screenshots[0].key(), photo.key());
}

#[test]
fn missing_directories_are_empty_but_broken_ones_do_not_hide_other_profiles() {
    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path()).unwrap();
    let folder = profile_folder(&data, "Visible");
    for name in [
        "a.JPEG",
        "b.jpg",
        "c.WebP",
        "d.png",
        "note.txt",
        "e.png.old",
    ] {
        fs::write(folder.join(name), b"data").unwrap();
    }
    let broken = profile_folder(&data, "Broken");
    fs::remove_dir(&broken).unwrap();
    fs::write(broken, b"not a directory").unwrap();
    fs::remove_dir(profile_folder(&data, "Empty")).unwrap();
    let gallery = workspace(&data);
    assert_eq!(gallery.screenshots.len(), 4);
    assert_eq!(gallery.skipped, ["Broken"]);
    assert!(gallery.screenshots[0].item.picture().is_err());
}

#[test]
fn export_preserves_duplicate_names_and_never_overwrites_a_destination() {
    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path()).unwrap();
    for name in ["A", "B"] {
        let folder = profile_folder(&data, name);
        fs::write(folder.join("same.png"), name).unwrap();
    }
    let shots = workspace(&data).screenshots;
    assert_eq!(shots.len(), 2);
    assert_ne!(shots[0].key(), shots[1].key());
    let path = temp.path().join("album.zip");
    write_archive(&shots, &path).unwrap();
    fs::remove_file(shots[0].path()).unwrap();
    assert_eq!(
        write_archive(&shots[..1], &path).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    let mut zip = zip::ZipArchive::new(File::open(path).unwrap()).unwrap();
    assert_eq!(zip.len(), 2);
    for (index, shot) in shots.iter().enumerate() {
        let mut entry = zip.by_index(index).unwrap();
        assert!(entry.enclosed_name().is_some());
        let mut bytes = String::new();
        entry.read_to_string(&mut bytes).unwrap();
        assert_eq!(bytes, shot.instance().name());
    }
}

#[test]
fn stale_selections_cannot_copy_export_or_recycle_a_replacement() {
    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path()).unwrap();
    let folder = profile_folder(&data, "World");
    let path = folder.join("sunrise.png");
    image::RgbaImage::new(50, 30).save(&path).unwrap();
    let shots = workspace(&data).screenshots;
    let photo = &shots[0];
    let picture = photo.item.picture().unwrap();
    assert_eq!((picture.width, picture.height), (50, 30));
    assert_eq!(picture.png, fs::read(&path).unwrap());
    let thumb = image::load_from_memory(&photo.item.thumbnail_png().unwrap()).unwrap();
    assert_eq!((thumb.width(), thumb.height()), (50, 30));
    assert!(photo.same_capture(&workspace(&data).screenshots[0]));
    image::RgbaImage::new(800, 600).save(&path).unwrap();
    let updated = &workspace(&data).screenshots[0];
    assert!(!photo.same_capture(updated));
    assert!(photo.item.thumbnail_png().is_err());
    let thumb = image::load_from_memory(&updated.item.thumbnail_png().unwrap()).unwrap();
    assert_eq!((thumb.width(), thumb.height()), (480, 360));
    fs::write(&path, b"changed").unwrap();
    let archive = temp.path().join("photos.zip");
    assert!(photo.item.picture().is_err());
    assert!(write_archive(&shots, &archive).is_err());
    assert!(!archive.exists());
    assert!(photo.recycle_checked(&data.into()).is_err());
    assert_eq!(fs::read(path).unwrap(), b"changed");
}

#[cfg(unix)]
#[test]
fn link_substitution_cannot_redirect_a_selected_file() {
    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path()).unwrap();
    let folder = profile_folder(&data, "Links");
    let path = folder.join("test.png");
    image::RgbaImage::new(32, 16).save(&path).unwrap();
    let original = fs::read(&path).unwrap();
    let shots = workspace(&data).screenshots;
    let outside = temp.path().join("outside.png");
    fs::rename(&path, &outside).unwrap();
    std::os::unix::fs::symlink(&outside, &path).unwrap();
    assert!(workspace(&data).screenshots.is_empty());
    assert!(shots[0].item.open().is_err());
    assert!(shots[0].item.thumbnail_png().is_err());
    assert!(shots[0].recycle_checked(&data.into()).is_err());
    assert_eq!(fs::read(outside).unwrap(), original);
}

#[test]
fn oversized_screenshots_fail_before_reading_pixels_on_every_attempt() {
    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path()).unwrap();
    let folder = profile_folder(&data, "Screenshots");
    // Valid IHDRs followed by an empty IDAT. A pixel read would instead report invalid data.
    for (name, header) in [
        (
            "34032x21728.png",
            b"\x00\x00\x84\xf0\x00\x00\x54\xe0\x08\x06\x00\x00\x00\x2d\x21\x60\xb0",
        ),
        (
            "6144x5120-gray.png",
            b"\x00\x00\x18\x00\x00\x00\x14\x00\x08\x00\x00\x00\x00\x99\x44\xbe\x9d",
        ),
        (
            "8192x8192-gray.png",
            b"\x00\x00\x20\x00\x00\x00\x20\x00\x08\x00\x00\x00\x00\x57\xc1\x95\x85",
        ),
    ] {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend_from_slice(header);
        png.extend_from_slice(b"\0\0\0\0IDAT");
        fs::write(folder.join(name), png).unwrap();
    }
    let gallery = workspace(&data);
    assert_eq!(gallery.screenshots.len(), 3);
    for shot in gallery.screenshots {
        if shot.name() == "34032x21728.png" {
            assert_eq!(
                shot.item.image_bytes().unwrap_err().kind(),
                io::ErrorKind::FileTooLarge
            );
        }
        for _ in 0..3 {
            let error = shot.item.picture().err().unwrap();
            assert_eq!(error.kind(), io::ErrorKind::FileTooLarge);
            assert_eq!(
                shot.item.thumbnail_png().unwrap_err().kind(),
                io::ErrorKind::FileTooLarge
            );
        }
    }
}

#[test]
fn jpeg_and_webp_previews_return_decodable_png_data() {
    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path()).unwrap();
    let folder = profile_folder(&data, "World");
    for file in ["frame.jpg", "frame.webp"] {
        image::RgbImage::new(90, 60)
            .save(folder.join(file))
            .unwrap();
    }
    let gallery = workspace(&data);
    assert_eq!(gallery.screenshots.len(), 2);
    for shot in gallery.screenshots {
        let picture = shot.item.picture().unwrap();
        assert_eq!(image::guess_format(&picture.png).unwrap(), ImageFormat::Png);
        assert_eq!(
            image::load_from_memory(&picture.png)
                .unwrap()
                .into_rgba8()
                .dimensions(),
            (90, 60)
        );
    }
}
