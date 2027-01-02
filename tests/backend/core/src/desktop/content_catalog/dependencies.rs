// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Mutex;

use super::*;

#[path = "dependencies/selection.rs"]
mod selection;
use selection::assemble_listing;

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
        relations: Vec::new(),
    }
}

fn beta(mut version: VersionSummary) -> VersionSummary {
    version.channel = Some(ReleaseChannel::Beta);
    version
}

fn required(project: &str, pinned: Option<&str>) -> RequiredDependency {
    RequiredDependency {
        provider: Provider::Modrinth,
        project_id: Some(project.into()),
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
        published: None,
        loaders: Vec::new(),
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
    let chosen = newest_compatible(candidates, &target, Provider::Modrinth).unwrap();
    assert_eq!(chosen.id, "stable");

    let prereleases = vec![
        beta(version("beta-1", "lib", "1.21.1", "fabric", 2)),
        beta(version("beta-2", "lib", "1.21.1", "fabric", 3)),
    ];
    assert_eq!(
        newest_compatible(prereleases, &target, Provider::Modrinth)
            .unwrap()
            .id,
        "beta-2"
    );
    let incompatible = vec![version("forge", "lib", "1.21.1", "forge", 4)];
    assert!(newest_compatible(incompatible, &target, Provider::Modrinth).is_none());
}

#[test]
fn chosen_loader_accepts_the_loaders_that_run_its_mods() {
    let quilt = search_target("1.21.1", Some("quilt"));
    assert_eq!(quilt.loaders(), ["quilt", "fabric"]);
    let fabric_build = vec![version("fabric", "lib", "1.21.1", "fabric", 1)];
    assert!(newest_compatible(fabric_build, &quilt, Provider::Modrinth).is_some());

    let resource_pack = search_target("1.21.1", Some("minecraft"));
    assert_eq!(resource_pack.loaders(), ["minecraft"]);
    let any_loader = search_target("1.21.1", None);
    assert!(any_loader.loaders().is_empty());
    let untagged = vec![version("forge", "lib", "1.21.1", "forge", 1)];
    assert!(newest_compatible(untagged, &any_loader, Provider::Modrinth).is_some());
}

#[tokio::test]
async fn shared_requirements_and_cycles_are_visited_once_in_breadth_first_order() {
    let mut root = version("root-id", "root", "1.21.1", "fabric", 1);
    let mut foreign = required("306612", None);
    foreign.provider = Provider::CurseForge;
    root.dependencies = vec![
        required("b", None),
        foreign,
        required("a", None),
        required("b", None),
    ];
    let target = search_target("1.21.1", Some("fabric"));
    let listed = Mutex::new(Vec::new());
    let releases = async |id: &str| {
        listed.lock().unwrap().push(id.to_owned());
        let mut release = version(id, id, "1.21.1", "fabric", 1);
        release.dependencies = match id {
            "b" | "a" => vec![required("shared", None)],
            _ => vec![required("b", None), required("root", Some("root-id"))],
        };
        Ok(vec![release])
    };
    let rows = graph::resolve(Provider::Modrinth, &root, async |needs| {
        Ok(assemble_listing(needs, prefetched(), &target, &releases).await)
    })
    .await
    .unwrap();
    assert_eq!(
        rows.iter().map(|row| &*row.name).collect::<Vec<_>>(),
        ["b", "a", "shared"]
    );
    assert_eq!(listed.into_inner().unwrap(), ["b", "a", "shared"]);
}

pub(super) fn prefetched() -> Prefetched {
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
            version("pin-1", "pinned", "1.21.1", "fabric", 1),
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
    let resolved = assemble_listing(dependencies, prefetched(), &target, async |project| {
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
            ("stale-pin", None),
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
    assert_eq!(listed, ["missing", "newest", "offline"]);
}

#[tokio::test]
async fn wrong_target_or_wrong_project_never_substitutes_a_pinned_release() {
    for (game, loader, project) in [
        ("1.20.1", "fabric", "pinned"),
        ("1.21.1", "forge", "pinned"),
        ("1.21.1", "fabric", "other"),
    ] {
        let target = search_target(game, Some(loader));
        let rows = assemble_listing(
            vec![required(project, Some("pin-1"))],
            prefetched(),
            &target,
            async |_| panic!("must not list alternatives for a pin"),
        )
        .await;
        assert!(matches!(rows[0].release, DependencyRelease::Unavailable));
    }
}

#[tokio::test]
async fn an_indirect_pin_replaces_a_default_and_prunes_its_obsolete_requirements() {
    let mut root = version("main", "root", "1.21.1", "fabric", 1);
    root.dependencies = vec![required("pinned", None), required("a", None)];
    let target = search_target("1.21.1", Some("fabric"));
    let releases = async |id: &str| {
        let mut release = version("latest", id, "1.21.1", "fabric", 1);
        release.dependencies = match id {
            "a" => vec![required("pinned", Some("pin-1"))],
            "pinned" => vec![required("obsolete", None)],
            _ => vec![],
        };
        Ok(vec![release])
    };
    let resolve = async |needs| Ok(assemble_listing(needs, prefetched(), &target, &releases).await);
    let rows = graph::resolve(Provider::Modrinth, &root, &resolve)
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(selected(&rows[0].release), Some("pin-1"));
    root.dependencies.push(required("pinned", Some("pin-2")));
    assert!(
        graph::resolve(Provider::Modrinth, &root, resolve)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn replaced_releases_cannot_conflict_with_the_root_or_another_pin() {
    let mut root = version("main", "root", "1.21.1", "fabric", 1);
    root.dependencies = vec![
        required("a", None),
        required("x", None),
        required("b", Some("b2")),
    ];
    let target = search_target("1.21.1", Some("fabric"));
    let mut old = version("old", "a", "1.21.1", "fabric", 1);
    old.dependencies = vec![required("b", Some("b2"))];
    let pinned = HashMap::from([
        ("old".into(), old),
        ("b1".into(), version("b1", "b", "1.21.1", "fabric", 1)),
        ("b2".into(), version("b2", "b", "1.21.1", "fabric", 1)),
    ]);
    let releases = async |id: &str| {
        let mut release = version("latest", id, "1.21.1", "fabric", 2);
        release.dependencies = match id {
            "a" => vec![required("b", Some("b1")), required("root", Some("other"))],
            "x" => vec![required("a", Some("old"))],
            _ => vec![],
        };
        Ok(vec![release])
    };
    let lookup = async |needs| {
        let data = Prefetched {
            projects: HashMap::new(),
            pinned: pinned.clone(),
        };
        Ok(assemble_listing(needs, data, &target, &releases).await)
    };
    let rows = graph::resolve(Provider::Modrinth, &root, &lookup)
        .await
        .unwrap();
    assert_eq!(
        rows.iter()
            .filter_map(|row| selected(&row.release))
            .collect::<Vec<_>>(),
        ["old", "latest", "b2"]
    );
    root.dependencies.push(required("root", Some("other")));
    let error = graph::resolve(Provider::Modrinth, &root, lookup)
        .await
        .err()
        .unwrap();
    assert!(error.contains("Conflicting releases for root"));
}

#[tokio::test]
async fn preview_looks_past_newer_game_versions_without_replacing_the_first_page() {
    use crate::desktop::content_catalog::{Cursor, PageCursor};
    let project = project("lib", "Library");
    let target = search_target("1.20.1", Some("fabric"));
    let page = Page {
        items: vec![version("latest", "lib", "1.21.1", "fabric", 5)],
        next: Some(PageCursor::new(Cursor::Modrinth(16))),
    };
    let matched = preview_with(&project, &page, &target, async || {
        Ok(vec![version("older", "lib", "1.20.1", "fabric", 1)])
    })
    .await
    .unwrap()
    .unwrap();
    assert_eq!(matched.id, "older");
    assert_eq!(page.items[0].id, "latest");
    let failed = preview_with(&project, &page, &target, async || Err("offline".into())).await;
    assert_eq!(failed.err().as_deref(), Some("offline"));
}

#[tokio::test]
async fn curseforge_pack_previews_use_game_compatibility_without_mod_loader_tags() {
    let mut project = project("1234", "Pack");
    project.source = Provider::CurseForge;
    let mut pack = version("pack", "1234", "1.21.1", "fabric", 1);
    pack.loaders.clear();
    let page = Page {
        items: vec![pack],
        next: None,
    };
    for (loader, expected) in [("minecraft", true), ("datapack", true), ("fabric", false)] {
        let target = search_target("1.21.1", Some(loader));
        let release = preview_release(&project, &page, &target).await.unwrap();
        assert_eq!(release.is_some(), expected);
    }
}

#[test]
fn a_bundle_needs_a_downloadable_root_and_every_required_file() {
    use crate::desktop::content_catalog::bundle::tests::catalog_file;

    let mut root = version("main", "root", "1.21.1", "fabric", 1);
    let mut library = version("lib", "lib", "1.21.1", "fabric", 1);
    let mut dependency = ResolvedDependency {
        dependency: required("lib", None),
        name: "Library".into(),
        icon_url: None,
        release: DependencyRelease::Compatible(Box::new(library.clone())),
    };
    root.files.push(catalog_file("main.jar", "root"));
    assert_eq!(bundle_files(&root, &[]).unwrap()[0].name(), "main.jar");
    assert!(bundle_files(&root, std::slice::from_ref(&dependency)).is_none());
    library.files.push(catalog_file("lib.jar", "lib"));
    dependency.release = DependencyRelease::Compatible(Box::new(library));
    let files = bundle_files(&root, std::slice::from_ref(&dependency)).unwrap();
    assert_eq!(
        files.iter().map(VersionFile::name).collect::<Vec<_>>(),
        ["main.jar", "lib.jar"]
    );
    root.files.clear();
    assert!(bundle_files(&root, &[dependency]).is_none());
}

#[tokio::test]
async fn cancellation_wins_even_when_the_dependency_lookup_is_ready() {
    use crate::desktop::content_catalog::{Query, read_lookup};
    let query = Query::Dependencies(DependencyRequest {
        provider: Provider::Modrinth,
        root: Box::new(version("main", "root", "1.21.1", "fabric", 1)),
        game_version: "1.21.1".into(),
        loader: Some("fabric".into()),
    });
    tokio::task::spawn_blocking(move || {
        let result = read_lookup(None, query.clone(), std::future::ready(()));
        assert_eq!(result.err().as_deref(), Some("Lookup cancelled."));
        let result = read_lookup(None, query, std::future::pending());
        assert!(matches!(result, Ok(Lookup::Dependencies(rows)) if rows.is_empty()));
    })
    .await
    .unwrap();
}
