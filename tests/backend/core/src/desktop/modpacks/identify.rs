// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn instance(root: &Path, name: &str) {
    let version = root.join("versions").join(name);
    fs::create_dir_all(&version).unwrap();
    fs::write(version.join(format!("{name}.json")), "{}").unwrap();
}

#[test]
fn launcher_drop_collects_distinct_configured_directories_without_a_sibling_tree() {
    let folder = tempfile::tempdir().unwrap();
    let base = folder.path();
    let first = base.join("One/.minecraft");
    let second = base.join("Two");
    instance(&first, "Same");
    instance(&second, "Same");
    instance(&second, "Another");
    fs::create_dir_all(second.join("versions/empty")).unwrap();
    let first = axlauncher_storage::canonical_game_path(&first).unwrap();
    let second = axlauncher_storage::canonical_game_path(&second).unwrap();
    let check = |name: &str| {
        let source = base.join(name);
        fs::write(&source, []).unwrap();
        let DroppedFile::Launcher(found) = inspect_drop(source.clone(), || false).unwrap() else {
            panic!("expected a launcher");
        };
        assert_eq!(found[&first], BTreeSet::from(["Same".into()]));
        assert_eq!(
            found[&second],
            BTreeSet::from(["Same".into(), "Another".into()])
        );
        assert!(
            matches!(inspect_drop(source, || true), Ok(DroppedFile::Launcher(groups)) if groups.is_empty())
        );
    };
    fs::write(
        base.join("hmcl.json"),
        serde_json::json!({"configurations":{
            "one":{"gameDir":"One/.minecraft"}, "two":{"gameDir":second},
            "duplicate":{"gameDir":first}, "gone":{"gameDir":"Gone"}
        }})
        .to_string(),
    )
    .unwrap();
    check("HMCL.jar");
    fs::create_dir_all(base.join(".hmcl/config")).unwrap();
    fs::write(
        base.join(".hmcl/config/game-directories.json"),
        r#"{"directories":[{"path":"One/.minecraft"},{"path":"Two"}]}"#,
    )
    .unwrap();
    check("HMCL.exe");
    fs::create_dir(base.join("PCL")).unwrap();
    fs::write(base.join("PCL/Setup.ini"), "\u{feff}LaunchFolderSelect:One/.minecraft\nLaunchFolders:Second>Two|First>One/.minecraft|Missing>Gone").unwrap();
    check("PCL.exe");
}

#[cfg(windows)]
fn local_link(target: &str, wide: bool) -> Vec<u8> {
    let mut bytes = vec![
        0x4c, 0, 0, 0, 1, 0x14, 2, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46, 3,
    ];
    bytes.resize(76, 0);
    bytes.extend([2, 0, 0, 0]);
    let header: u32 = if wide { 36 } else { 28 };
    let base = header + 17;
    let suffix = base + u32::try_from(target.len()).unwrap() + 1;
    let mut info = Vec::new();
    for word in [0, header, 1, header, base, 0, suffix] {
        info.extend(word.to_le_bytes());
    }
    if wide {
        info.extend((suffix + 1).to_le_bytes());
        let length = u32::try_from(target.encode_utf16().count()).unwrap() * 2;
        info.extend((suffix + 3 + length).to_le_bytes());
    }
    for word in [17u32, 3, 42, 16] {
        info.extend(word.to_le_bytes());
    }
    info.push(0);
    info.extend(
        target
            .bytes()
            .map(|byte| if byte.is_ascii() { byte } else { b'?' }),
    );
    info.extend([0, 0]);
    if wide {
        info.extend(
            target
                .encode_utf16()
                .chain([0, 0])
                .flat_map(u16::to_le_bytes),
        );
    }
    let len = u32::try_from(info.len()).unwrap();
    info[..4].copy_from_slice(&len.to_le_bytes());
    bytes.extend(info);
    bytes
}

#[cfg(windows)]
#[test]
fn launcher_drop_uses_the_shortcut_target_and_rejects_broken_or_unrelated_links() {
    let folder = tempfile::tempdir().unwrap();
    let game = folder.path().join("游戏");
    let root = game.join(".minecraft");
    instance(&root, "Play");
    instance(&folder.path().join(".minecraft"), "Wrong");
    let link = folder.path().join("My launcher.LNK");
    let target = game.join("Plain Craft Launcher 2.exe");
    fs::write(&link, local_link(target.to_str().unwrap(), true)).unwrap();
    let inspect = || inspect_drop(link.clone(), || false);
    assert!(inspect().is_err());
    fs::write(&target, []).unwrap();
    let expected = axlauncher_storage::canonical_game_path(&root).unwrap();
    assert!(
        matches!(inspect(), Ok(DroppedFile::Launcher(found)) if found.contains_key(&expected)
        && !found.values().any(|names| names.contains("Wrong")))
    );
    let other = game.join("other.exe");
    fs::write(&other, []).unwrap();
    fs::write(&link, local_link(other.to_str().unwrap(), true)).unwrap();
    assert!(inspect().is_err());
    let mut oversized = local_link(target.to_str().unwrap(), true);
    oversized.resize(8193, 0);
    fs::write(&link, oversized).unwrap();
    assert!(inspect().is_err());
}

#[cfg(windows)]
#[test]
fn launcher_drop_checks_shell_link_bounds_and_local_paths() {
    let target = r"C:\Games\HMCL-3.6.jar";
    let link = local_link(target, false);
    assert_eq!(shell_link::local_target(&link), Some(PathBuf::from(target)));
    for end in 0..link.len() {
        assert!(shell_link::local_target(&link[..end]).is_none());
    }
    for offset in [0, 4, 20, 76, 80, 84, 88, 96, 104] {
        let mut damaged = link.clone();
        damaged[offset..offset + 4].fill(0xff);
        assert!(shell_link::local_target(&damaged).is_none(), "{offset}");
    }
    for path in [
        r"\\host\share\PCL.exe",
        r"\\?\C:\PCL.exe",
        r"C:\..\PCL.exe",
        r"C:\file:PCL.exe",
        r".\HMCL.jar",
    ] {
        assert!(shell_link::local_target(&local_link(path, false)).is_none());
    }
}

#[test]
fn launcher_drops_find_only_the_local_minecraft_tree() {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().join(".minecraft");
    instance(&root, "Meadow");
    let expected = axlauncher_storage::canonical_game_path(&root).unwrap();
    let check = |path| {
        assert!(matches!(inspect_drop(path, || false),
            Ok(DroppedFile::Launcher(found)) if found.contains_key(&expected)));
    };
    check(folder.path().to_owned());
    check(root.clone());
    for name in [
        "PCL.exe",
        "PCL2.exe",
        "PCL-CE 2.11.exe",
        "Plain Craft Launcher 2.exe",
        "HMCL-3.6.15.jar",
        "hmcl.EXE",
        "BakaXL.exe",
        "MinecraftLauncher.exe",
    ] {
        let file = folder.path().join(name);
        fs::write(&file, []).unwrap();
        check(file);
    }
    let inside = root.join("HMCL.jar");
    fs::write(&inside, []).unwrap();
    check(inside);
}

#[test]
fn launcher_drop_rejects_unrelated_files_and_missing_or_fake_versions() {
    let folder = tempfile::tempdir().unwrap();
    for name in ["PCLoader.jar", "other.exe", "HMCL.jar.zip", "PCL.lnk"] {
        let file = folder.path().join(name);
        fs::write(&file, []).unwrap();
        assert!(!matches!(
            inspect_drop(file, || false),
            Ok(DroppedFile::Launcher(_))
        ));
    }
    let file = folder.path().join("BakaXL.exe");
    fs::write(&file, []).unwrap();
    let missing = || {
        assert!(matches!(
            inspect_drop(file.clone(), || false),
            Ok(DroppedFile::Launcher(found)) if found.is_empty()
        ))
    };
    missing();
    let root = folder.path().join(".minecraft");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("versions"), []).unwrap();
    missing();
}

#[test]
fn local_curseforge_matching_checks_the_client_file_size_and_hash() {
    let sha1 = "a9993e364706816aba3e25717850c26c9cd0d89d";
    let mut file = File {
        id: 2,
        mod_id: 1,
        game_id: MINECRAFT_GAME_ID,
        display_name: "Pack".into(),
        file_name: "pack.zip".into(),
        file_length: 3,
        download_url: None,
        is_available: true,
        game_versions: vec![],
        file_date: None,
        file_fingerprint: None,
        release_type: None,
        download_count: None,
        is_server_pack: None,
        server_pack_file_id: None,
        sortable_game_versions: vec![],
        dependencies: vec![],
        hashes: vec![FileHash {
            algo: FileHash::SHA1,
            value: sha1.to_uppercase(),
        }],
    };
    assert!(forge_match(&file, sha1, 3));
    assert!(!forge_match(&file, sha1, 4));
    assert!(!forge_match(&file, "different", 3));
    file.is_server_pack = Some(true);
    assert!(!forge_match(&file, sha1, 3));
}

#[test]
fn link_persists_verified_archive_digest_and_the_option_choices() {
    let found = ArchiveMatch {
        artwork: ArtworkSource::Urls {
            icon: None,
            cover: None,
        },
        project: ProjectRef::new(Platform::Modrinth, "project"),
        version: VersionRef::new(Platform::Modrinth, "v1"),
        label: "Release".into(),
        file_name: "pack.mrpack".into(),
    };
    let sha1 = "a".repeat(40);
    let options = BTreeSet::from(["mods/optional.jar".into()]);
    let (link, _) = found.into_link(sha1.clone(), options.clone()).unwrap();
    assert_eq!(link.archive_sha1, sha1);
    assert_eq!(link.options, options);
}
