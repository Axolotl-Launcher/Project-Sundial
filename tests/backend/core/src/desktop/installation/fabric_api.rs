// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_spi::modrinth::{VersionFile, VersionHashes};

fn version(game: &str, number: &str, files: Vec<VersionFile>) -> Version {
    Version {
        id: "ePjQp2Ir".into(),
        project_id: PROJECT.into(),
        name: "Fabric API".into(),
        version_number: number.into(),
        version_type: VersionType::Release,
        date_published: "2026-02-01T00:00:00Z".into(),
        game_versions: vec![game.into()],
        loaders: vec![LOADER.into()],
        files,
        changelog: None,
        changelog_url: None,
        author_id: None,
        status: None,
        featured: None,
        downloads: None,
        dependencies: Vec::new(),
    }
}

fn file(name: &str, primary: bool) -> VersionFile {
    VersionFile {
        filename: name.into(),
        url: format!("https://cdn.modrinth.com/data/{PROJECT}/{name}"),
        size: 1,
        primary,
        file_type: None,
        hashes: VersionHashes {
            sha1: Some("a9993e364706816aba3e25717850c26c9cd0d89d".into()),
            sha512: None,
        },
    }
}

#[test]
fn a_matching_release_supplies_the_primary_file() {
    let versions = vec![version(
        "1.21.1",
        "0.116.0+1.21.1",
        vec![file("sources.jar", false), file("fabric-api.jar", true)],
    )];

    let selected = select(&versions, "1.21.1").expect("a matching file");

    assert_eq!(selected.version, "0.116.0+1.21.1");
    assert_eq!(selected.file_name, "fabric-api.jar");
    assert!(selected.sha1.is_some());
}

#[test]
fn another_game_version_is_not_selected() {
    let versions = vec![version(
        "1.20.1",
        "0.92.2+1.20.1",
        vec![file("a.jar", true)],
    )];

    assert_eq!(select(&versions, "1.21.1"), None);
    assert_eq!(select(&[], "1.21.1"), None);
}

#[test]
fn a_version_without_files_is_skipped() {
    let versions = vec![version("1.21.1", "0.116.0+1.21.1", Vec::new())];

    assert_eq!(select(&versions, "1.21.1"), None);
}

fn version_of_type(
    game: &str,
    number: &str,
    kind: VersionType,
    files: Vec<VersionFile>,
) -> Version {
    let mut item = version(game, number, files);
    item.version_type = kind;
    item
}

#[test]
fn a_release_is_preferred_over_a_newer_beta() {
    let versions = vec![
        version_of_type(
            "1.21.1",
            "0.117.0-beta",
            VersionType::Beta,
            vec![file("beta.jar", true)],
        ),
        version_of_type(
            "1.21.1",
            "0.116.0",
            VersionType::Release,
            vec![file("release.jar", true)],
        ),
    ];

    let selected = select(&versions, "1.21.1").expect("a matching file");

    assert_eq!(selected.version, "0.116.0");
    assert_eq!(selected.file_name, "release.jar");
}

#[test]
fn a_beta_is_used_when_no_release_exists() {
    let versions = vec![version_of_type(
        "24w45a",
        "0.117.0-beta",
        VersionType::Beta,
        vec![file("beta.jar", true)],
    )];

    let selected = select(&versions, "24w45a").expect("a matching beta");

    assert_eq!(selected.file_name, "beta.jar");
}

#[test]
fn an_unsafe_file_name_is_skipped() {
    let versions = vec![
        version("1.21.1", "0.117.0", vec![file("../evil.jar", true)]),
        version("1.21.1", "0.116.0", vec![file("fabric-api.jar", true)]),
    ];

    let selected = select(&versions, "1.21.1").expect("a safe file");

    assert_eq!(selected.file_name, "fabric-api.jar");
}

#[test]
fn another_loader_is_not_selected() {
    let mut other = version("1.21.1", "0.116.0", vec![file("a.jar", true)]);
    other.loaders = vec!["quilt".into()];

    assert_eq!(select(&[other], "1.21.1"), None);
}
