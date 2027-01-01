// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::io::Write;
use zip::{ZipWriter, write::SimpleFileOptions};

fn bundle(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (path, bytes) in files {
        zip.start_file(*path, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn picture(width: u32, height: u32, format: image::ImageFormat) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    image::RgbImage::new(width, height)
        .write_to(&mut cursor, format)
        .unwrap();
    cursor.into_inner()
}

#[test]
fn chooses_landscape_by_contents_and_converts_disguised_jpeg() {
    use image::ImageFormat::{Jpeg, Png};
    let bytes = bundle(&[
        ("__MACOSX/ghost.png", &picture(128, 64, Png)),
        ("phone.jpg", &picture(64, 128, Jpeg)),
        ("preview.png", &picture(40, 40, Png)),
        ("small.png", &picture(32, 16, Png)),
        ("game/hero.png", &picture(80, 45, Jpeg)),
    ]);
    let stored = cover(&bytes, "game.zip").unwrap().0;
    assert_eq!(image::guess_format(&stored).unwrap(), Png);
    assert_eq!(
        ImageReader::new(Cursor::new(stored))
            .with_guessed_format()
            .unwrap()
            .into_dimensions()
            .unwrap(),
        (80, 45)
    );
}

#[test]
fn follows_only_the_matching_nested_zip_and_stops_at_one_level() {
    let png = picture(80, 45, image::ImageFormat::Png);
    let inner = bundle(&[("main.png", &png)]);
    let outer = bundle(&[("bonus.zip", b"not a zip"), ("main.zip", &inner)]);
    assert_eq!(cover(&outer, "main.zip").unwrap().0, png);
    assert!(cover(&outer, "other.zip").is_err());
    assert!(cover(&bundle(&[("main.zip", &outer)]), "main.zip").is_err());
}

#[test]
fn rejects_invalid_images_and_oversized_members() {
    let bytes = bundle(&[("main.png", b"invalid")]);
    assert!(cover(&bytes, "main.zip").is_err());
    assert!(read_member(&mut archive(&bytes).unwrap(), 0, 4).is_err());
}

#[test]
fn skips_oversized_and_truncated_images_when_a_cover_is_usable() {
    let mut partial = picture(128, 72, image::ImageFormat::Png);
    partial.truncate(partial.len() - 24);
    assert!(quality(&partial).is_some());
    assert!(normalize_bytes(InstanceArt::Cover, partial.clone(), false).is_err());
    let valid = picture(80, 45, image::ImageFormat::Png);
    let large = vec![0; usize::try_from(MAX_BYTES).unwrap() + 1];
    let zip = bundle(&[
        ("large.jpg", &large),
        ("broken.png", &partial),
        ("cover.png", &valid),
    ]);
    assert_eq!(cover(&zip, "main.zip").unwrap().0, valid);
}

#[test]
fn wallpaper_is_a_local_override_and_reset_restores_the_pack() {
    use crate::desktop::{
        events::DesktopLifecycle,
        instance_discovery::discover_root,
        instance_model::InstanceRoot,
        instance_queries::{load_artwork, save_artwork},
    };
    use axlauncher_state::profile::{self, Game};
    use axlauncher_storage::{DataDir, DataPath, InstanceFiles};
    use futures::executor::block_on;

    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path()).unwrap();
    let folder =
        profile::create(data.path(DataPath::Profiles), "Test", Game::new("1.21.11")).unwrap();
    let entry = discover_root(&data, &InstanceRoot::Workspace)
        .instances
        .remove(0);
    let lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let kind = InstanceArt::Cover;
    let pack = picture(64, 32, image::ImageFormat::Png);
    InstanceFiles::new(&folder)
        .set_pack_artwork(kind, &pack)
        .unwrap();
    let png = picture(80, 45, image::ImageFormat::Png);
    let custom = cover(&bundle(&[("main.png", &png)]), "main.zip").unwrap();
    block_on(save_wallpaper(
        &events,
        data.clone().into(),
        entry.clone(),
        custom,
    ))
    .unwrap();
    assert_eq!(
        block_on(load_artwork(kind, &events, &entry)).unwrap(),
        Some(ArtworkImage::Custom(png))
    );
    let restored = block_on(save_artwork(kind, &events, data.into(), entry, None)).unwrap();
    assert_eq!(restored, Some(ArtworkImage::Pack(pack)));
    assert!(!kind.path(&folder).exists());
}
