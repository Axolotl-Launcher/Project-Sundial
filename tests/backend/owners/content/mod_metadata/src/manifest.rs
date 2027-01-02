// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use std::io::{Cursor, Write};

fn archive(entries: &[(&str, &str)]) -> Cursor<Vec<u8>> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in entries {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap()
}

#[test]
fn fabric_quilt_and_forge_descriptors_preserve_ids_versions_and_mixins() {
    let jar = archive(&[
        (
            "fabric.mod.json",
            r#"{"id":"fabric-example","version":"1.2","mixins":["one.json",{"config":"two.json"}]}"#,
        ),
        (
            "quilt.mod.json",
            r#"{"quilt_loader":{"id":"quilt-example","version":"2","metadata":{"name":"Example"}},"mixin":"quilt.json"}"#,
        ),
        (
            "META-INF/mods.toml",
            "[[mods]]\nmodId = 'first'\nversion = '3'\n[[mods]]\nmodId = 'second'",
        ),
        (
            "META-INF/MANIFEST.MF",
            "Manifest-Version: 1.0\r\nMixinConfigs: forge.\r\n json\r\n",
        ),
    ]);
    let mods = read_manifest(jar).unwrap();
    assert_eq!(mods.len(), 4);
    assert_eq!(mods[0].id, "fabric-example");
    assert!(mods[0].mixin_configs.contains(&"two.json".to_owned()));
    assert_eq!(mods[1].name.as_deref(), Some("Example"));
    assert!(mods[2].mixin_configs.contains(&"forge.json".to_owned()));
    assert_eq!(mods[3].id, "second");
}

#[test]
fn oversized_descriptors_are_skipped_and_malformed_descriptors_report_errors() {
    let oversized = "x".repeat(MAX_DESCRIPTOR as usize + 1);
    assert!(
        read_manifest(archive(&[("fabric.mod.json", &oversized)]))
            .unwrap()
            .is_empty()
    );
    assert!(read_manifest(archive(&[("fabric.mod.json", "{")])).is_err());
}

#[test]
fn drop_classification_uses_root_content_and_preserves_ambiguous_packs() {
    let meta = ("pack.mcmeta", r#"{"pack":{"pack_format":15}}"#);
    let assets = ("assets/example/texture.png", "texture");
    let data = ("data/example/function/test.mcfunction", "say hello");
    assert_eq!(
        archive_kinds(archive(&[meta, assets, data])).unwrap(),
        [ArchiveKind::Resources, ArchiveKind::Data]
    );
    assert_eq!(
        archive_kinds(archive(&[
            meta,
            assets,
            data,
            ("fabric.mod.json", r#"{"id":"demo"}"#)
        ]))
        .unwrap(),
        [ArchiveKind::Mod]
    );
    assert_eq!(
        archive_kinds(archive(&[("shaders/world0/main.fsh", "source")])).unwrap(),
        [ArchiveKind::Shaders]
    );
}

#[test]
fn drop_classification_prioritizes_forge_mods_over_assets() {
    let meta = ("pack.mcmeta", r#"{"pack":{"pack_format":3}}"#);
    let assets = ("assets/example/texture.png", "texture");
    let info = (
        "mcmod.info",
        r#"[{"modid":"example","mcversion":"1.12.2"}]"#,
    );
    let class = ("example/Mod.class", "class");
    let manifest = "META-INF/MANIFEST.MF";
    for entries in [
        vec![info],
        vec![info, assets, meta],
        vec![
            class,
            (manifest, "FMLCorePlugin: example.Mod\r\n"),
            assets,
            meta,
        ],
        vec![class, (manifest, "TweakClass: example.Mod\n")],
    ] {
        assert_eq!(
            archive_kinds(archive(&entries)).unwrap(),
            [ArchiveKind::Mod]
        );
    }
    for entries in [
        vec![("assets/mcmod.info", "[]")],
        vec![(manifest, "FMLCorePlugin: example.Mod")],
        vec![class, (manifest, "TweakClass: ")],
        vec![
            class,
            (manifest, "Manifest-Version: 1.0\n\nTweakClass: example.Mod"),
        ],
    ] {
        assert!(archive_kinds(archive(&entries)).unwrap().is_empty());
    }
}

#[test]
fn drop_classification_rejects_unrelated_and_invalid_archives() {
    let meta = ("pack.mcmeta", r#"{"pack":{"pack_format":15}}"#);
    let assets = ("assets/example/texture.png", "texture");
    let data = ("data/example/function/test.mcfunction", "say hello");
    for entries in [
        vec![("lib/fabric.mod.json", "{}")],
        vec![("shaders/license.txt", "")],
        vec![meta],
        vec![assets],
        vec![("pack.mcmeta", "invalid"), data],
    ] {
        assert!(archive_kinds(archive(&entries)).unwrap().is_empty());
    }
    assert!(archive_kinds(Cursor::new(b"not a zip")).is_err());
}
