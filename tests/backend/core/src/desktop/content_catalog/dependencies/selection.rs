// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[path = "../../../../../owners/content/instance_content/src/operations/plan/dependency_cases.rs"]
mod dependency_cases;

#[tokio::test]
async fn manual_download_resolves_the_default_dependency_for_quilt() {
    let target = search_target("1.21.1", Some("quilt"));
    for (expected, versions) in dependency_cases::cases() {
        let rows = assemble(
            vec![required("dep", None)],
            prefetched(),
            &target,
            async |_| {
                Ok(versions
                    .iter()
                    .cloned()
                    .map(|value| {
                        crate::desktop::content_catalog::modrinth::version_summary(
                            serde_json::from_value(value).unwrap(),
                        )
                    })
                    .collect())
            },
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
    let rows = assemble(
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
