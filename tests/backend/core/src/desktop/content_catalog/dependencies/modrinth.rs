// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_spi::modrinth::{DependencyType, VersionDependency};

use super::*;

fn dependency(
    project: Option<&str>,
    version: Option<&str>,
    kind: DependencyType,
) -> VersionDependency {
    VersionDependency {
        project_id: project.map(str::to_owned),
        version_id: version.map(str::to_owned),
        file_name: None,
        dependency_type: kind,
    }
}

#[test]
fn required_dependencies_with_either_identifier_are_kept() {
    let published = [
        dependency(Some("P7dR8mSH"), None, DependencyType::Required),
        dependency(Some("AANobbMI"), Some("tFw0iWAk"), DependencyType::Required),
        dependency(Some("mOgUt4GM"), None, DependencyType::Optional),
        dependency(Some("Ha28R6CL"), None, DependencyType::Incompatible),
        dependency(Some("9s6osm5g"), None, DependencyType::Embedded),
        dependency(None, Some("gx7ZDjvA"), DependencyType::Required),
        dependency(None, None, DependencyType::Required),
    ];
    assert_eq!(
        crate::desktop::content_catalog::model::Relations::modrinth(&published).required,
        [
            RequiredDependency {
                provider: Provider::Modrinth,
                project_id: Some("P7dR8mSH".into()),
                version_id: None,
            },
            RequiredDependency {
                provider: Provider::Modrinth,
                project_id: Some("AANobbMI".into()),
                version_id: Some("tFw0iWAk".into()),
            },
            RequiredDependency {
                provider: Provider::Modrinth,
                project_id: None,
                version_id: Some("gx7ZDjvA".into()),
            },
        ]
    );
}

#[test]
fn modrinth_versions_carry_their_required_dependencies() {
    let version = axlauncher_spi::modrinth::Version {
        id: "lPghydfa".into(),
        project_id: "LNytGWDc".into(),
        name: "Example".into(),
        version_number: "1.0.0".into(),
        version_type: axlauncher_spi::modrinth::VersionType::Release,
        date_published: "2026-02-01T00:00:00Z".into(),
        game_versions: vec!["1.21.1".into()],
        loaders: vec!["fabric".into()],
        files: Vec::new(),
        changelog: None,
        changelog_url: None,
        author_id: None,
        status: None,
        featured: None,
        downloads: None,
        dependencies: vec![
            dependency(Some("P7dR8mSH"), None, DependencyType::Required),
            dependency(Some("mOgUt4GM"), None, DependencyType::Optional),
        ],
    };
    let summary = version_summary(version);
    assert_eq!(summary.dependencies.len(), 1);
    assert_eq!(
        summary.dependencies[0].project_id.as_deref(),
        Some("P7dR8mSH")
    );
}

#[tokio::test]
async fn version_only_pins_resolve_to_their_project_or_remain_visible() {
    use super::super::{DependencyRelease, search_target, tests::prefetched};
    let mut required = crate::desktop::content_catalog::model::Relations::modrinth(&[
        dependency(None, Some("pin-1"), DependencyType::Required),
        dependency(None, Some("missing"), DependencyType::Required),
    ])
    .required;
    let data = prefetched();
    identify_projects(&mut required, &data.pinned);
    let target = search_target("1.21.1", Some("fabric"));
    let rows = assemble(required, data, &target, async |_| {
        panic!("unexpected release search")
    })
    .await;
    assert_eq!(rows[0].name, "Pinned Lib");
    assert!(
        matches!(&rows[0].release, DependencyRelease::Compatible(release) if release.id == "pin-1")
    );
    assert_eq!(rows[1].name, "missing");
    assert!(matches!(rows[1].release, DependencyRelease::Unavailable));
}

fn page(offset: u32) -> Vec<Version> {
    let mut items = Vec::new();
    for index in offset..offset + 50 {
        let mut version: Version = serde_json::from_value(serde_json::json!({
            "id": format!("beta{index}"), "project_id": "dep", "name": "Example", "version_number": "1",
            "date_published": "2026-02-01T00:00:00Z", "version_type": "beta", "game_versions": ["1.21.1"],
            "loaders": ["fabric"], "dependencies": [], "files": []
        })).unwrap();
        if index == 49 {
            version.project_id = "other".into();
        }
        items.push(version);
    }
    items
}

fn long_page(offset: u32) -> Vec<Version> {
    if offset < 200 {
        return page(offset);
    }
    let mut items = page(199);
    items.truncate(2);
    items[1].version_type = axlauncher_spi::modrinth::VersionType::Release;
    items
}

#[tokio::test]
async fn raw_modrinth_windows_advance_before_project_filtering() {
    let target = super::super::search_target("1.21.1", Some("fabric"));
    let offsets = std::cell::RefCell::new(Vec::new());
    let winner = required("dep", &target, async |query| {
        assert_eq!(query.project.as_str(), "dep");
        assert_eq!(query.filters.game_versions, ["1.21.1"]);
        assert_eq!(query.filters.loaders, ["fabric"]);
        let offset = query.filters.offset.unwrap_or_default();
        offsets.borrow_mut().push(offset);
        Ok(long_page(offset))
    })
    .await
    .unwrap()
    .unwrap();
    assert_eq!(winner.id, "beta200");
    assert_eq!(offsets.into_inner(), [0, 50, 100, 150, 200]);
}

async fn first_page(number: usize) -> Result<Vec<Version>, CatalogError> {
    if number > 1 {
        return std::future::pending().await;
    }
    Ok(page(0))
}

#[tokio::test]
async fn modrinth_never_commits_a_partial_or_repeated_window() {
    use futures::FutureExt;
    let target = super::super::search_target("1.21.1", None);
    let repeated = required("dep", &target, async |_| Ok(page(0))).await;
    assert!(repeated.is_err());
    let failed = required("dep", &target, async |query| {
        query
            .filters
            .offset
            .is_none()
            .then(|| page(0))
            .ok_or(CatalogError::Transport)
    })
    .await;
    assert!(failed.is_err());
    let requests = std::cell::Cell::new(0);
    let lookup = required("dep", &target, async |_| {
        requests.set(requests.get() + 1);
        first_page(requests.get()).await
    });
    assert!(lookup.now_or_never().is_none());
    assert_eq!(requests.get(), 2);
    assert!(
        required("dep", &target, async |_| Ok(Vec::new()))
            .await
            .unwrap()
            .is_none()
    );
}
