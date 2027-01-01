// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn changing_profiles_replaces_only_the_managed_skin_pack() {
    let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    fs::create_dir(&root).unwrap();
    let pack = ManagedFile::OfflineSkinPack.path(&root);
    let options = ManagedFile::InstanceOptions.path(&root);
    let original = "lang:zh_cn\r\nresourcePacks:[\"vanilla\",\"file/user.zip\"]\r\n";
    fs::write(&options, original).unwrap();
    sync(&pack, &options, Some((b"first", [75, 0]))).unwrap();
    sync(&pack, &options, Some((b"second", [75, 0]))).unwrap();
    let selected = fs::read_to_string(&options).unwrap();
    assert_eq!(selected.matches("file/Axolotl-Offline-Skin.zip").count(), 1);
    let mut archive = ZipArchive::new(Cursor::new(fs::read(&pack).unwrap())).unwrap();
    let mut body = String::new();
    archive
        .by_name("assets/minecraft/textures/entity/player/wide/steve.png")
        .unwrap()
        .read_to_string(&mut body)
        .unwrap();
    assert_eq!(body, "second");
    let jar = root.join("client.jar");
    ZipWriter::new(fs::File::create(&jar).unwrap())
        .finish()
        .unwrap();
    let before = fs::read(&pack).unwrap();
    assert!(apply(&pack, &options, Some(b"third"), &jar, "snapshot").is_err());
    assert_eq!(fs::read(&pack).unwrap(), before);
    assert_eq!(fs::read_to_string(&options).unwrap(), selected);
    assert_eq!(pack_format(&jar, "1.12.2"), Some([3, 0]));
    apply(&pack, &options, None, &jar, "snapshot").unwrap();
    assert_eq!(fs::read_to_string(&options).unwrap(), original);
    assert!(!pack.exists());
    fs::write(&pack, b"user pack").unwrap();
    assert!(sync(&pack, &options, Some((b"new", [75, 0]))).is_err());
    assert_eq!(fs::read(&pack).unwrap(), b"user pack");
    fs::remove_dir_all(root).unwrap();
}
