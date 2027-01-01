// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn forge() -> ProjectRef {
    ProjectRef::new(Platform::CurseForge, 42)
}

fn fallback_request() -> PlanRequest<u32> {
    let mut request = request(&["root"]);
    request.equivalences.push((reference("root"), forge()));
    request
}

fn counterpart_catalog() -> Catalog {
    Catalog {
        forge: [(
            42,
            json!({
                "id": 101, "modId": 42, "gameId": 432, "displayName": "Forge file",
                "fileName": "example.jar", "fileLength": 3, "isAvailable": true,
                "gameVersions": [GAME, "Fabric"], "fileDate": "2026-02-01T00:00:00Z",
                "releaseType": 1, "hashes": [{ "algo": 1, "value": HASH }],
                "downloadUrl": "https://mediafilez.forgecdn.net/files/0/101/example.jar",
            }),
        )]
        .into(),
        ..Catalog::default()
    }
}

async fn assert_uses_forge(catalog: &Catalog) {
    let plan = plan(Some(catalog), catalog, fallback_request())
        .await
        .unwrap();
    assert!(plan.unresolved().is_empty());
    assert_eq!(plan.install()[0].record.project, forge());
    assert_eq!(
        plan.notes(),
        &[PlanNote {
            project: forge(),
            kind: PlanNoteKind::SourceFallback {
                requested: reference("root")
            }
        }]
    );
}

#[tokio::test]
async fn selected_project_with_no_compatible_version_uses_its_counterpart() {
    assert_uses_forge(&counterpart_catalog()).await;
}

#[tokio::test]
async fn a_suggested_alternate_keeps_the_source_on_both_checkout_rows() {
    let mut catalog = counterpart_catalog();
    catalog.versions.insert(
        "parent".into(),
        vec![version(
            "parent",
            "stable",
            vec![edge(Some("root"), None, "optional")],
        )],
    );
    let mut input = fallback_request();
    input.roots = vec![reference("parent")];
    input.accepted_optionals.push(reference("root"));
    let parts = plan(Some(&catalog), &catalog, input)
        .await
        .unwrap()
        .into_parts();
    assert!(parts.unresolved.is_empty());
    assert!(
        parts
            .install
            .iter()
            .any(|install| install.record.project == forge())
    );
    assert_eq!(parts.optional[0].project, reference("root"));
    for project in [forge(), reference("root")] {
        assert_eq!(
            parts.sources.suggested_by(&project).next(),
            Some(&reference("parent"))
        );
    }
}

#[tokio::test]
async fn unavailable_selected_project_uses_its_counterpart() {
    let mut catalog = counterpart_catalog();
    catalog.deleted.insert("root".into());
    assert_uses_forge(&catalog).await;
}

#[tokio::test]
async fn missing_download_uses_its_counterpart() {
    let mut catalog = counterpart_catalog();
    let mut manual = version("root", "manual", Vec::new());
    manual["files"] = json!([]);
    catalog.versions.insert("root".into(), vec![manual]);
    assert_uses_forge(&catalog).await;
}

#[tokio::test]
async fn transport_error_keeps_the_selected_source_unresolved() {
    let mut catalog = counterpart_catalog();
    catalog.offline.insert("root".into());
    let plan = plan(Some(&catalog), &catalog, fallback_request())
        .await
        .unwrap();
    assert!(plan.install().is_empty());
    assert!(plan.notes().is_empty());
    assert_eq!(
        plan.unresolved()[0].project.as_ref(),
        Some(&reference("root"))
    );
    assert_eq!(plan.unresolved()[0].reason, UnresolvedReason::Catalog);
}

#[tokio::test]
async fn an_incompatible_counterpart_leaves_the_original_error() {
    let mut catalog = counterpart_catalog();
    catalog.deleted.insert("root".into());
    catalog.forge.get_mut(&42).unwrap()["gameVersions"] = json!(["1.20.1", "Fabric"]);
    let plan = plan(Some(&catalog), &catalog, fallback_request())
        .await
        .unwrap();
    assert!(plan.install().is_empty());
    assert!(plan.notes().is_empty());
    assert_eq!(
        plan.unresolved()[0].project.as_ref(),
        Some(&reference("root"))
    );
    assert_eq!(
        plan.unresolved()[0].reason,
        UnresolvedReason::ProjectUnavailable
    );
}

#[tokio::test]
async fn fallback_catalog_error_preserves_the_original_reason_and_names_the_offline_source() {
    let mut catalog = counterpart_catalog();
    catalog.deleted.insert("root".into());
    catalog.forge_offline = true;
    let plan = plan(Some(&catalog), &catalog, fallback_request())
        .await
        .unwrap();
    let [error] = plan.unresolved() else {
        panic!("expected one unresolved root")
    };
    assert!(plan.install().is_empty());
    assert_eq!(error.project.as_ref(), Some(&reference("root")));
    assert_eq!(error.reason, UnresolvedReason::ProjectUnavailable);
    assert_eq!(error.unavailable_fallback, Some(Platform::CurseForge));
}

#[tokio::test]
async fn a_preferred_alternate_beta_does_not_displace_a_curseforge_release() {
    let mut catalog = counterpart_catalog();
    let mut parent = catalog.forge[&42].clone();
    parent["modId"] = json!(43);
    parent["id"] = json!(102);
    parent["dependencies"] = json!([{"modId": 42, "relationType": 3}]);
    catalog.forge.insert(43, parent);
    let mut beta = version("root", "beta", Vec::new());
    beta["version_type"] = json!("beta");
    catalog.versions.insert("root".into(), vec![beta]);
    let mut input = fallback_request();
    let parent = ProjectRef::new(Platform::CurseForge, 43);
    input.roots = vec![parent.clone()];
    let parts = plan(Some(&catalog), &catalog, input)
        .await
        .unwrap()
        .into_parts();
    assert!(parts.unresolved.is_empty());
    assert!(parts.notes.is_empty());
    assert_eq!(parts.install.len(), 2);
    assert_eq!(parts.install[0].record.project, forge());
    assert_eq!(parts.sources.required_by(&forge()).next(), Some(&parent));
}

#[tokio::test]
async fn an_offline_dependency_source_blocks_previews_and_reports_a_retryable_error() {
    for (offline, online, online_channel) in [
        ("original", "alternate", Some("beta")),
        ("alternate", "original", Some("alpha")),
        ("alternate", "original", None),
        ("alternate", "original", Some("release")),
    ] {
        let catalog = dependency_outage(offline, online, online_channel);
        let mut input = request(&["root"]);
        input
            .equivalences
            .push((reference("original"), reference("alternate")));
        let result = plan(Some(&catalog), &catalog, input).await.unwrap();
        assert_outage_result(result, online_channel == Some("release"));
    }
}

fn dependency_outage(offline: &str, online: &str, channel: Option<&str>) -> Catalog {
    let mut catalog = Catalog::default();
    catalog.offline.insert(offline.into());
    catalog.versions.insert(
        "root".into(),
        vec![version(
            "root",
            "stable",
            vec![edge(Some("original"), None, "required")],
        )],
    );
    if let Some(channel) = channel {
        let mut published = version(online, "candidate", Vec::new());
        published["version_type"] = json!(channel);
        catalog.versions.insert(online.into(), vec![published]);
    }
    catalog
}

fn assert_outage_result(result: ContentPlan<u32>, release_available: bool) {
    if release_available {
        assert!(result.unresolved().is_empty());
        assert_eq!(projects(&result), ["original", "root"]);
        return;
    }
    assert_eq!(projects(&result), ["root"]);
    let parts = result.into_parts();
    let [error] = parts.unresolved.as_slice() else {
        panic!("expected one unresolved dependency");
    };
    assert_eq!(error.reason, UnresolvedReason::Catalog);
    assert_eq!(error.project.as_ref(), Some(&reference("original")));
    assert_eq!(
        parts.sources.unresolved_by(error).next(),
        Some(&reference("root"))
    );
}
