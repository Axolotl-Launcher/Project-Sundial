// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::{ContentInstance, ProjectDetails, tests::fixture};
use axlauncher_content_index::{ContentPath, FileStamp};
use axlauncher_instance_content::plan::InstalledFile;
use axlauncher_state::profile;
use std::sync::Arc;

#[tokio::test]
async fn install_title_limits_names_and_falls_back_to_files() {
    let root = tempfile::tempdir().unwrap();
    let data = axlauncher_storage::DataDir::isolated(root.path()).unwrap();
    let profiles = data.path(axlauncher_storage::DataPath::Profiles);
    profile::create(
        profiles,
        "Mods",
        profile::Game::new("1.21.11").with_loader("fabric", None),
    )
    .unwrap();
    let instance = ContentInstance::new(&profile::discover(profiles).instances.remove(0));
    let single = fixture(instance.clone(), &["alpha"]).await;
    assert_eq!(single.download_summary().item_names, ["alpha.jar"]);
    let mut batch = fixture(instance, &["alpha", "beta", "gamma", "omega"]).await;
    let projects = batch
        .installs()
        .map(|(project, _, _)| project.clone())
        .collect::<Vec<_>>();
    for (project, title) in projects.into_iter().zip(["One", "Two", "Three", "Four"]) {
        Arc::get_mut(&mut batch.0).unwrap().projects.insert(
            project,
            ProjectDetails {
                name: title.into(),
                icon: None,
            },
        );
    }
    assert_eq!(
        batch.download_summary().item_names,
        ["One", "Two", "Three…"]
    );
    let plan = Arc::get_mut(&mut batch.0).unwrap();
    let project = plan.resolved.install.remove(0).record.project;
    plan.resolved.install.clear();
    plan.projects.get_mut(&project).unwrap().icon = Some("icon".into());
    plan.resolved.enable.push(InstalledFile {
        project,
        version: None,
        sha1: "a9993e364706816aba3e25717850c26c9cd0d89d".parse().unwrap(),
        path: ContentPath::new("mods/alpha.jar.disabled".into()).unwrap(),
        stamp: FileStamp {
            size: 3,
            mtime_ns: 0,
        },
        enabled: false,
    });
    let summary = batch.download_summary();
    assert_eq!(summary.item_names, ["One"]);
    assert_eq!(summary.icons, ["icon"]);
}
