// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

pub(super) async fn assemble_listing(
    dependencies: Vec<RequiredDependency>,
    data: Prefetched,
    target: &SearchTarget,
    list: impl AsyncFn(&str) -> Result<Vec<VersionSummary>, String>,
) -> Vec<ResolvedDependency> {
    assemble(dependencies, data, target, async |project| {
        let mut versions = RequiredVersions::default();
        for item in list(project)
            .await?
            .into_iter()
            .filter(|v| v.project_id == project)
        {
            versions.consider(item, target, Provider::Modrinth);
        }
        Ok(versions.best())
    })
    .await
}

#[path = "../../../../../owners/content/instance_content/src/operations/plan/dependency_cases.rs"]
mod dependency_cases;

fn summary(value: serde_json::Value) -> VersionSummary {
    crate::desktop::content_catalog::modrinth::version_summary(
        serde_json::from_value(value).unwrap(),
    )
}

#[tokio::test]
async fn manual_download_resolves_the_default_dependency_for_quilt() {
    let target = search_target("1.21.1", Some("quilt"));
    for (expected, versions) in dependency_cases::cases() {
        let listing: Vec<_> = versions.into_iter().map(summary).collect();
        let rows = assemble_listing(
            vec![required("dep", None)],
            prefetched(),
            &target,
            async |_| Ok(listing.clone()),
        )
        .await;
        assert_eq!(selected(&rows[0].release), Some(expected));
        assert_eq!(
            rows[0].primary_download().unwrap().name(),
            format!("{expected}.jar")
        );
    }
}

#[tokio::test]
async fn required_versions_discard_other_projects_and_sort_incomplete_metadata_last() {
    let target = search_target("1", Some("fabric"));
    let mut unknown = version("a", "dep", "1", "fabric", 4);
    unknown.channel = None;
    let mut missing = beta(version("b", "dep", "1", "fabric", 3));
    missing.date = None;
    let mut invalid = missing.clone();
    invalid.date = Some("invalid".into());
    let rows = assemble_listing(
        vec![required("dep", None)],
        prefetched(),
        &target,
        async |_| {
            Ok(vec![
                unknown.clone(),
                missing.clone(),
                invalid.clone(),
                version("other", "other", "1", "fabric", 4),
                beta(version("good", "dep", "1", "fabric", 1)),
            ])
        },
    )
    .await;
    assert_eq!(selected(&rows[0].release), Some("good"));
    assert!(rows[0].primary_download().is_none());
}
