// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[path = "dependency_cases.rs"]
mod dependency_cases;

#[tokio::test]
async fn checkout_resolves_the_default_dependency_for_quilt() {
    for (expected, versions) in dependency_cases::cases() {
        let mut catalog = Catalog::default();
        let mut root = version(
            "root",
            "root-version",
            vec![edge(Some("dep"), None, "required")],
        );
        root["loaders"] = json!(["quilt"]);
        catalog.versions.insert("root".into(), vec![root]);
        catalog.versions.insert("dep".into(), versions);
        let mut query = request(&["root"]);
        query.target = Target::new(
            vec!["quilt".into(), "fabric".into()],
            GAME.into(),
            Channel::Release,
        );
        let result = plan(Some(&catalog), &catalog, query).await.unwrap();
        assert!(result.unresolved().is_empty());
        let chosen = &result.install()[0].record;
        assert_eq!(chosen.reference.id(), expected);
        assert_eq!(chosen.file_name, Some(format!("{expected}.jar")));
    }
}

fn preview(project: &str, id: &str, channel: &str) -> serde_json::Value {
    let mut item = version(project, id, Vec::new());
    item["version_type"] = json!(channel);
    item
}

#[tokio::test]
async fn a_failed_mismatch_probe_requests_retry() {
    let mut catalog = Catalog::default();
    catalog.probe_offline.insert("probe".into());
    let result = plan(Some(&catalog), &catalog, request(&["probe"]))
        .await
        .unwrap();
    assert_eq!(result.unresolved()[0].reason, UnresolvedReason::Catalog);
}

#[tokio::test]
async fn a_preview_update_ceiling_keeps_checkout_release_first() {
    let mut catalog = Catalog::default();
    catalog.versions.insert(
        "root".into(),
        vec![
            version("root", "stable", vec![edge(Some("dep"), None, "required")]),
            preview("root", "root-beta", "beta"),
        ],
    );
    catalog.versions.insert(
        "dep".into(),
        vec![
            version("dep", "dep-stable", Vec::new()),
            preview("dep", "dep-alpha", "alpha"),
        ],
    );
    for channel in [Channel::Beta, Channel::Alpha] {
        let mut input = request(&["root"]);
        input.target = Target::new(vec!["fabric".into()], GAME.into(), channel);
        let result = plan(Some(&catalog), &catalog, input).await.unwrap();
        assert!(result.unresolved().is_empty());
        assert_eq!(
            result
                .install()
                .iter()
                .map(|item| item.record.reference.id())
                .collect::<Vec<_>>(),
            ["dep-stable", "stable"]
        );
        assert!(result.notes().is_empty());
    }
}

#[tokio::test]
async fn enabling_a_disabled_alpha_marks_selected_projects_and_dependencies() {
    let mut catalog = Catalog::default();
    catalog.versions.insert(
        "root".into(),
        vec![version(
            "root",
            "stable",
            vec![edge(Some("preview"), None, "required")],
        )],
    );
    catalog.versions.insert(
        "preview".into(),
        vec![preview("preview", "alphafile", "alpha")],
    );
    for (root, enabled) in [("preview", false), ("root", false), ("root", true)] {
        let mut input = request(&[root]);
        input.installed.0.push(InstalledFile {
            project: reference("preview"),
            version: Some(VersionRef::new(Platform::Modrinth, "alphafile")),
            sha1: HASH.parse().unwrap(),
            path: ContentPath::new("mods/preview.jar".into()).unwrap(),
            stamp: FileStamp {
                size: 3,
                mtime_ns: 0,
            },
            enabled,
        });
        let result = plan(Some(&catalog), &catalog, input).await.unwrap();
        assert!(result.unresolved().is_empty());
        assert_eq!(result.enable().len(), usize::from(!enabled));
        assert_eq!(
            result.notes().iter().any(
                |note| note.project == reference("preview") && note.kind == PlanNoteKind::Alpha
            ),
            !enabled
        );
    }
}

#[tokio::test]
async fn jei_resolves_beta_only_mezzconfig_the_same_as_a_direct_selection() {
    let mut catalog = Catalog::default();
    let mut beta = preview("mezzconfig", "0.7.4", "beta");
    beta["dependencies"] = json!([edge(Some("fabric-api"), None, "required")]);
    let mut releases = [
        version(
            "jei",
            "30.42.0.236",
            vec![edge(Some("mezzconfig"), None, "required")],
        ),
        beta,
        preview("mezzconfig", "0.8.0", "alpha"),
        version("fabric-api", "0.161.0+26.2", Vec::new()),
    ];
    for item in &mut releases {
        item["game_versions"] = json!(["26.2"]);
        let key = item["project_id"].as_str().unwrap().to_owned();
        catalog.versions.entry(key).or_default().push(item.take());
    }
    for roots in [vec!["jei"], vec!["mezzconfig", "jei"]] {
        let mut input = request(&roots);
        input.target = Target::new(vec!["fabric".into()], "26.2".into(), Channel::Release);
        let result = plan(Some(&catalog), &catalog, input).await.unwrap();
        assert!(result.unresolved().is_empty());
        assert_eq!(projects(&result), ["fabric-api", "jei", "mezzconfig"]);
        assert_eq!(result.install()[2].record.reference.id(), "0.7.4");
        assert_eq!(
            result.notes(),
            &[PlanNote {
                project: reference("mezzconfig"),
                kind: PlanNoteKind::Beta
            }]
        );
        let sources = result.into_parts().sources;
        assert_eq!(
            sources.required_by(&reference("mezzconfig")).next(),
            Some(&reference("jei"))
        );
        assert_eq!(
            sources.required_by(&reference("fabric-api")).next(),
            Some(&reference("mezzconfig"))
        );
    }
}

#[tokio::test]
async fn alpha_is_reported_for_pinned_and_unpinned_dependencies() {
    let mut catalog = Catalog::default();
    catalog.versions.extend([
        (
            "root".into(),
            vec![version(
                "root",
                "release",
                vec![
                    edge(None, Some("pin"), "required"),
                    edge(Some("dep"), None, "required"),
                ],
            )],
        ),
        (
            "fixed".into(),
            vec![
                version("fixed", "stable", Vec::new()),
                preview("fixed", "pin", "alpha"),
            ],
        ),
        ("dep".into(), vec![preview("dep", "preview", "alpha")]),
    ]);
    let result = plan(Some(&catalog), &catalog, request(&["root"]))
        .await
        .unwrap();
    assert_eq!(projects(&result), ["dep", "fixed", "root"]);
    assert_eq!(result.install()[1].record.reference.id(), "pin");
    assert_eq!(result.notes().len(), 2);
    assert!(
        result
            .notes()
            .iter()
            .all(|note| note.kind == PlanNoteKind::Alpha)
    );
    assert_eq!(
        result
            .into_parts()
            .sources
            .required_by(&reference("fixed"))
            .next(),
        Some(&reference("root"))
    );
}

#[tokio::test]
async fn failures_distinguish_game_loader_and_lookup_and_retain_each_parent() {
    let mut catalog = Catalog::default();
    let mut game = version("game", "[1.21,)", Vec::new());
    game["game_versions"] = json!(["1.20.1"]);
    let mut loader = preview("loader", "fabric-looking-label", "beta");
    loader["loaders"] = json!(["forge"]);
    catalog.versions.insert("game".into(), vec![game]);
    catalog.versions.insert("loader".into(), vec![loader]);
    catalog.offline.insert("offline".into());
    for root in ["a", "b"] {
        let mut needs: Vec<_> = ["game", "loader", "offline"]
            .into_iter()
            .map(|id| edge(Some(id), None, "required"))
            .collect();
        needs.push(edge(None, Some("unknown"), "required"));
        catalog
            .versions
            .insert(root.into(), vec![version(root, root, needs)]);
    }
    let parts = plan(Some(&catalog), &catalog, request(&["a", "b"]))
        .await
        .unwrap()
        .into_parts();
    assert_eq!(
        parts
            .unresolved
            .iter()
            .map(|item| item.reason)
            .collect::<Vec<_>>(),
        [
            UnresolvedReason::ProjectUnavailable,
            UnresolvedReason::MinecraftVersion,
            UnresolvedReason::Loader,
            UnresolvedReason::Catalog
        ]
    );
    for item in &parts.unresolved {
        assert_eq!(
            parts
                .sources
                .unresolved_by(item)
                .cloned()
                .collect::<Vec<_>>(),
            [reference("a"), reference("b")]
        );
    }
}

#[tokio::test]
async fn dependency_planning_finds_a_release_after_a_page_of_prereleases() {
    let mut catalog = Catalog::default();
    catalog.versions.insert(
        "root".into(),
        vec![version(
            "root",
            "root-version",
            vec![edge(Some("dep"), None, "required")],
        )],
    );
    let mut versions: Vec<_> = (0..100)
        .map(|index| {
            let mut item = version("dep", &format!("beta-{index}"), Vec::new());
            item["version_type"] = json!("beta");
            item
        })
        .collect();
    versions.push(version("dep", "stable", Vec::new()));
    catalog.versions.insert("dep".into(), versions);

    let result = plan(Some(&catalog), &catalog, request(&["root"]))
        .await
        .unwrap();
    assert!(result.unresolved().is_empty());
    assert_eq!(projects(&result), ["dep", "root"]);
    assert_eq!(result.install()[0].record.reference.id(), "stable");
}
