// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::SearchOrder;
use super::*;

#[test]
fn data_pack_filter_survives_pagination_as_a_project_type_facet() {
    let request = search_request(
        "terralith".into(),
        ProjectKind::DataPack,
        SearchOrder::Downloads,
        None,
        16,
    )
    .unwrap();
    let parameters = request.parameters();
    assert_eq!(parameters.query, "terralith");
    assert_eq!(parameters.offset, 16);
    assert_eq!(parameters.limit, PAGE_SIZE);
    assert_eq!(parameters.facets, [vec!["project_type:datapack"]]);
    assert_eq!(parameters.index, "downloads");
}

#[test]
fn instance_search_requires_the_exact_version_and_any_supported_loader() {
    use axlauncher_content_index::{Channel, Target};

    let target = SearchTarget::from_instance(Target::new(
        vec!["quilt".into(), "fabric".into()],
        "1.21.1".into(),
        Channel::Release,
    ));
    let request = search_request(
        "example".into(),
        ProjectKind::Mod,
        SearchOrder::Automatic,
        Some(&target),
        0,
    )
    .unwrap();
    assert_eq!(
        request.parameters().facets,
        [
            vec!["project_type:mod"],
            vec!["versions:1.21.1"],
            vec!["categories:quilt", "categories:fabric"]
        ]
    );
}

#[test]
fn local_alias_requires_game_and_loader_on_the_same_release() {
    use axlauncher_content_index::{Channel, Target};

    let target = SearchTarget::from_instance(Target::new(
        vec!["fabric".into()],
        "1.21.1".into(),
        Channel::Release,
    ));
    let version = |game: &str, loader: &str| Version {
        id: "lPghydfa".into(),
        project_id: "LNytGWDc".into(),
        name: "Example".into(),
        version_number: "1".into(),
        version_type: axlauncher_spi::modrinth::VersionType::Release,
        date_published: "2026-02-01T00:00:00Z".into(),
        game_versions: vec![game.into()],
        loaders: vec![loader.into()],
        files: Vec::new(),
        changelog: None,
        changelog_url: None,
        author_id: None,
        status: None,
        featured: None,
        downloads: None,
        dependencies: Vec::new(),
    };
    assert!(!version_matches_target(
        &version("1.21.1", "neoforge"),
        &target
    ));
    assert!(!version_matches_target(
        &version("1.20.1", "fabric"),
        &target
    ));
    assert!(version_matches_target(
        &version("1.21.1", "fabric"),
        &target
    ));
}

fn project_fixture() -> ProjectHit {
    ProjectHit {
        project_id: "P1OZGk5p".into(),
        slug: "test-plugin".into(),
        title: "Test Plugin".into(),
        description: String::new(),
        project_type: "mod".into(),
        all_project_types: vec!["plugin".into()],
        icon_url: None,
        downloads: 0,
        author: None,
        license: None,
        client_side: None,
        server_side: None,
        date_modified: None,
        date_created: None,
        categories: Vec::new(),
        featured_gallery: None,
        gallery: Vec::new(),
        follows: None,
        display_categories: Vec::new(),
        versions: Vec::new(),
    }
}

#[test]
fn filters_and_order_reach_the_provider_on_later_pages() {
    use crate::desktop::content_catalog::{SearchFilters, SearchRequest, SearchScope};
    let search = SearchRequest {
        category_ids: tokio::sync::OnceCell::new(),
        scope: SearchScope::Primary,
        term: String::from("tech"),
        kind: ProjectKind::Modpack,
        target: None,
        filters: SearchFilters {
            version: Some("1.21.1".into()),
            loader: Some("fabric"),
            tags: vec!["technology", "magic"],
        },
        order: SearchOrder::Newest,
    };
    let request = filtered_search(search.term.clone(), &search, 32).unwrap();
    let parameters = request.parameters();
    assert_eq!(parameters.offset, 32);
    assert_eq!(parameters.index, "newest");
    assert_eq!(
        parameters.facets,
        [
            vec!["project_type:modpack"],
            vec!["versions:1.21.1"],
            vec!["categories:fabric"],
            vec!["categories:technology", "categories:magic"]
        ]
    );
}

#[test]
fn search_card_loaders_are_separate_from_display_categories() {
    let mut hit = project_fixture();
    hit.categories = vec!["fabric".into(), "magic".into(), "neoforge".into()];
    hit.display_categories = vec!["magic".into()];
    let project = project_hit(hit, Provider::Modrinth);
    assert_eq!(project.loaders, ["fabric", "neoforge"]);
    assert_eq!(project.categories, ["magic"]);
}

#[test]
fn search_projection_uses_all_returned_types_when_present() {
    let project = project_hit(project_fixture(), Provider::Modrinth);
    assert_eq!(project.kinds, [ProjectKind::Plugin]);
}

#[tokio::test]
async fn counterpart_metadata_is_loaded_for_the_exact_provider_and_its_own_downloads() {
    use axlauncher_domain::content::{Platform, ProjectRef};

    let mut project = project_hit(project_fixture(), Provider::Modrinth);
    let pairs = PairMap::from_pairs(&[(
        ProjectRef::new(Platform::Modrinth, &project.id),
        ProjectRef::new(Platform::CurseForge, 42),
    )]);
    project.identify(&pairs);
    let reference = project.source_ref();
    let other = pairs
        .details(&reference, async |source, id| {
            assert_eq!(source, Provider::CurseForge);
            assert_eq!(id, "42");
            let mut hit = project_fixture();
            hit.project_id = id.to_owned();
            hit.downloads = 940;
            Ok(project_hit(hit, source))
        })
        .await
        .unwrap();
    assert_eq!(
        project.counterpart,
        Some((Provider::CurseForge, "42".into()))
    );
    assert_eq!(project.downloads, Some(0));
    assert_eq!(other.downloads, Some(940));
    assert!(
        pairs
            .details(&reference, async |_, _| Err::<ProjectSummary, _>(
                "unavailable".into()
            ))
            .await
            .is_none()
    );
}
