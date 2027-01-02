// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn png(width: u32, height: u32) -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(width, height, image::Rgba([10, 20, 30, 255]));
    let mut bytes = Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, ImageFormat::Png)
        .expect("encode");
    bytes.into_inner()
}

fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let temp = tempfile::tempdir().expect("tempdir");
    let instance = temp.path().join("instance");
    std::fs::create_dir(&instance).expect("instance directory");
    let source = temp.path().join("chosen.png");
    (temp, instance, source)
}

#[test]
fn a_chosen_icon_is_normalized_into_the_instance_directory() {
    let (temp, instance, source) = setup();
    std::fs::write(&source, png(64, 64)).expect("source");

    write_creation(InstanceArt::Icon, &source, &instance).expect("write");

    let written = std::fs::read(InstanceArt::Icon.path(&instance)).expect("written icon");
    assert!(written.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(!temp.path().join("stray").exists());
}

#[test]
fn an_oversized_cover_is_scaled_into_its_slot() {
    let (temp, instance, source) = setup();
    std::fs::write(&source, png(2048, 1024)).expect("source");

    write_creation(InstanceArt::Cover, &source, &instance).expect("write");

    let written = std::fs::read(InstanceArt::Cover.path(&instance)).expect("written cover");
    let decoded = image::load_from_memory(&written).expect("decode");
    assert!(decoded.width() <= 1920 && decoded.height() <= 1080);
    assert!(temp.path().exists());
}

#[test]
fn a_file_that_is_not_an_image_is_refused() {
    let (temp, instance, source) = setup();
    std::fs::write(&source, b"not an image").expect("source");

    assert!(write_creation(InstanceArt::Icon, &source, &instance).is_err());
    assert!(!InstanceArt::Icon.path(&instance).exists());
    assert!(temp.path().exists());
}
