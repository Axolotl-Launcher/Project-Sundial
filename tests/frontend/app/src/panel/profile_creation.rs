// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::choices::VersionCategory;
use super::{AUTOMATIC, LoaderBuild, LoaderCatalog, LoaderKind, loader_choices};
use axlauncher_core::desktop::launching::MinecraftVersionKind;
use axlauncher_core::desktop::settings::LauncherLanguage;
use axlauncher_state::profile::Game;
use axlauncher_ui::{SelectDelegate, SelectItem, SharedString, Task};

#[test]
fn a_late_loader_response_cannot_complete_a_new_selection() {
    let mut catalog = LoaderCatalog::default();
    let first = catalog.restart();
    catalog.loading(Task::ready(()));
    assert!(catalog.accepts(first));

    let second = catalog.restart();
    catalog.loading(Task::ready(()));
    assert!(!catalog.accepts(first));
    assert!(catalog.accepts(second));

    catalog.restart();
    assert!(!catalog.accepts(second));
    assert!(
        catalog.request.is_none(),
        "a restart cancels the pending query"
    );
}

#[test]
fn loader_labels_do_not_change_the_build_ids_saved_to_the_profile() {
    let mut catalog = LoaderCatalog::default();
    let kind = Some(LoaderKind::Forge);
    assert!(
        catalog
            .build_choices(kind, LauncherLanguage::English)
            .is_none()
    );
    catalog.ready(vec![LoaderBuild::new("47.4.28".into(), true)]);
    for (language, automatic_label, stability_label) in [
        (LauncherLanguage::English, "Automatic", "Recommended"),
        (LauncherLanguage::SimplifiedChinese, "自动", "推荐"),
    ] {
        let choices = catalog.build_choices(kind, language).unwrap();
        let automatic = choices.position(&SharedString::from(AUTOMATIC)).unwrap();
        assert_eq!(
            choices.item(automatic).unwrap().title().as_ref(),
            automatic_label
        );
        let exact = choices.position(&SharedString::from("47.4.28")).unwrap();
        assert_eq!(
            choices.item(exact).unwrap().title().as_ref(),
            format!("47.4.28 · {stability_label}")
        );
        assert_eq!(choices.item(exact).unwrap().value().as_ref(), "47.4.28");
    }

    catalog.restart();
    assert!(
        catalog
            .build_choices(kind, LauncherLanguage::English)
            .is_none()
    );
}

#[test]
fn vanilla_loader_label_follows_the_launcher_language() {
    for (language, expected) in [
        (LauncherLanguage::English, "Vanilla"),
        (LauncherLanguage::SimplifiedChinese, "原版"),
    ] {
        let choices = loader_choices(language);
        let vanilla = choices
            .position(&SharedString::from(Game::VANILLA_KIND))
            .unwrap();
        assert_eq!(choices.item(vanilla).unwrap().title().as_ref(), expected);
    }
}

#[test]
fn a_version_category_matches_only_its_own_kind() {
    use MinecraftVersionKind::*;

    for (category, kind, accepted) in [
        (VersionCategory::All, Release, true),
        (VersionCategory::All, AprilFools, true),
        (VersionCategory::Release, Release, true),
        (VersionCategory::Release, Snapshot, false),
        (VersionCategory::Snapshot, Snapshot, true),
        (VersionCategory::Snapshot, AprilFools, false),
        (VersionCategory::Snapshot, PreRelease, false),
        (VersionCategory::Candidates, PreRelease, true),
        (VersionCategory::Candidates, ReleaseCandidate, true),
        (VersionCategory::Candidates, Snapshot, false),
        (VersionCategory::Fools, AprilFools, true),
        (VersionCategory::Fools, Snapshot, false),
        (VersionCategory::Ancient, Ancient, true),
        (VersionCategory::Ancient, Release, false),
    ] {
        assert_eq!(category.accepts(kind), accepted, "{category:?} {kind:?}");
    }
}

#[test]
fn a_version_category_round_trips_through_its_choice_id() {
    for category in [
        VersionCategory::All,
        VersionCategory::Release,
        VersionCategory::Snapshot,
        VersionCategory::Candidates,
        VersionCategory::Fools,
        VersionCategory::Ancient,
    ] {
        assert_eq!(VersionCategory::parse(category.id()), Some(category));
    }
    assert_eq!(VersionCategory::parse("old_beta"), None);
}
