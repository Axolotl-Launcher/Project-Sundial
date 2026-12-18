// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn preview(project: &str, id: &str, channel: &str) -> serde_json::Value {
    let mut item = version(project, id, Vec::new());
    item["version_type"] = json!(channel);
    item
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
