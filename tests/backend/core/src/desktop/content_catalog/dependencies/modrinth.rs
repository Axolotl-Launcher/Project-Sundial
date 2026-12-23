// SPDX-FileCopyrightText: 2026 Axolotl Team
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
