// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Mutex;

use super::*;

fn version(id: &str, project: &str, game: &str, loader: &str, day: u8) -> VersionSummary {
    VersionSummary {
        id: id.into(),
        project_id: project.into(),
        number: id.into(),
        date: Some(format!("2026-01-{day:02}T10:00:00Z")),
        channel: Some(ReleaseChannel::Release),
        game_versions: vec![game.into()],
        loaders: vec![loader.into()],
        files: Vec::new(),
        external_downloads: Vec::new(),
        dependencies: Vec::new(),
    }
}

fn beta(mut version: VersionSummary) -> VersionSummary {
    version.channel = Some(ReleaseChannel::Beta);
    version
}

fn required(project: &str, pinned: Option<&str>) -> RequiredDependency {
    RequiredDependency {
        provider: Provider::Modrinth,
        project_id: project.into(),
        version_id: pinned.map(str::to_owned),
    }
}

fn project(id: &str, name: &str) -> ProjectSummary {
    ProjectSummary {
        source: Provider::Modrinth,
        counterpart: None,
        id: id.into(),
        slug: None,
        name: name.into(),
        summary: String::new(),
        icon_url: Some(format!("https://cdn.modrinth.com/data/{id}/icon.png")),
        cover_url: None,
        author: None,
        kinds: Vec::new(),
        name_zh: None,
        name_en: None,
        downloads: None,
        follows: None,
        updated: None,
        categories: Vec::new(),
    }
}

fn selected(release: &DependencyRelease) -> Option<&str> {
    match release {
        DependencyRelease::Compatible(version) => Some(version.id.as_str()),
        DependencyRelease::Unavailable | DependencyRelease::Failed(_) => None,
    }
}

#[test]
fn newest_stable_release_wins_over_newer_prereleases_and_other_targets() {
    let target = search_target("1.21.1", Some("fabric"));
    let candidates = vec![
        version("old", "lib", "1.21.1", "fabric", 1),
        beta(version("beta", "lib", "1.21.1", "fabric", 9)),
        version("stable", "lib", "1.21.1", "fabric", 5),
        version("other-game", "lib", "1.20.1", "fabric", 8),
        version("other-loader", "lib", "1.21.1", "neoforge", 7),
    ];
    let chosen = newest_compatible(candidates, &target).unwrap();
    assert_eq!(chosen.id, "stable");

    let prereleases = vec![
        beta(version("beta-1", "lib", "1.21.1", "fabric", 2)),
        beta(version("beta-2", "lib", "1.21.1", "fabric", 3)),
    ];
    assert_eq!(
        newest_compatible(prereleases, &target).unwrap().id,
        "beta-2"
    );
    let incompatible = vec![version("forge", "lib", "1.21.1", "forge", 4)];
    assert!(newest_compatible(incompatible, &target).is_none());
}

#[test]
fn chosen_loader_accepts_the_loaders_that_run_its_mods() {
    let quilt = search_target("1.21.1", Some("quilt"));
    assert_eq!(quilt.loaders(), ["quilt", "fabric"]);
    let fabric_build = vec![version("fabric", "lib", "1.21.1", "fabric", 1)];
    assert!(newest_compatible(fabric_build, &quilt).is_some());

    let resource_pack = search_target("1.21.1", Some("minecraft"));
    assert_eq!(resource_pack.loaders(), ["minecraft"]);
    let any_loader = search_target("1.21.1", None);
    assert!(any_loader.loaders().is_empty());
    let untagged = vec![version("forge", "lib", "1.21.1", "forge", 1)];
    assert!(newest_compatible(untagged, &any_loader).is_some());
}

#[test]
fn duplicate_and_foreign_dependencies_are_collapsed_in_published_order() {
    let mut foreign = required("306612", None);
    foreign.provider = Provider::CurseForge;
    let unique = unique(
        Provider::Modrinth,
        vec![
            required("b", Some("pin")),
            foreign,
            required("a", None),
            required("b", None),
        ],
    );
    assert_eq!(unique, [required("b", Some("pin")), required("a", None)]);
}

fn prefetched() -> Prefetched {
    Prefetched {
        projects: [
            ("pinned", "Pinned Lib"),
            ("newest", "Newest Lib"),
            ("missing", "Missing Lib"),
        ]
        .into_iter()
        .map(|(id, name)| (id.to_owned(), project(id, name)))
        .collect(),
        pinned: [(
            "pin-1".to_owned(),
            version("pin-1", "pinned", "1.20.1", "fabric", 1),
        )]
        .into_iter()
        .collect(),
    }
}

fn listing(project: &str) -> Result<Vec<VersionSummary>, String> {
    match project {
        "newest" | "stale-pin" => Ok(vec![
            version("v1", project, "1.21.1", "fabric", 1),
            version("v2", project, "1.21.1", "fabric", 2),
        ]),
        "missing" => Ok(vec![version("forge", project, "1.21.1", "forge", 3)]),
        _ => Err("CurseForge returned HTTP 503.".to_owned()),
    }
}

#[tokio::test]
async fn every_dependency_is_reported_with_a_pin_newest_release_or_reason() {
    let target = search_target("1.21.1", Some("fabric"));
    let listed = Mutex::new(Vec::new());
    let dependencies = vec![
        required("pinned", Some("pin-1")),
        required("newest", None),
        required("missing", None),
        required("offline", None),
        required("stale-pin", Some("deleted")),
    ];
    let resolved = assemble(dependencies, prefetched(), &target, async |project| {
        listed.lock().unwrap().push(project.to_owned());
        listing(project)
    })
    .await;

    let summary: Vec<_> = resolved
        .iter()
        .map(|entry| (entry.name.as_str(), selected(&entry.release)))
        .collect();
    assert_eq!(
        summary,
        [
            ("Pinned Lib", Some("pin-1")),
            ("Newest Lib", Some("v2")),
            ("Missing Lib", None),
            ("offline", None),
            ("stale-pin", Some("v2")),
        ]
    );
    assert!(matches!(
        resolved[2].release,
        DependencyRelease::Unavailable
    ));
    assert!(
        matches!(&resolved[3].release, DependencyRelease::Failed(error) if error.contains("503"))
    );
    assert_eq!(resolved[3].icon_url, None);
    assert!(resolved[0].icon_url.is_some());
    let mut listed = listed.into_inner().unwrap();
    listed.sort();
    assert_eq!(listed, ["missing", "newest", "offline", "stale-pin"]);
}
