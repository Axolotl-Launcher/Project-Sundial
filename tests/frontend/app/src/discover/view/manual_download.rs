// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

#[test]
fn only_a_completed_lookup_can_authorize_a_root_only_save() {
    assert!(Dependencies::Idle.resolved().is_none());
    assert!(Dependencies::Loading.resolved().is_none());
    assert!(Dependencies::Failed("offline".into()).resolved().is_none());
    assert!(matches!(
        Dependencies::Ready(Vec::new()).resolved(),
        Some([])
    ));
}

#[test]
fn choices_follow_the_newest_stable_release_and_the_chosen_game_version() {
    // Newest first, as the catalog lists them.
    let (alpha_games, alpha_loaders) = (strings(&["26.3"]), strings(&["fabric"]));
    let (stable_games, stable_loaders) = (strings(&["1.21.1"]), strings(&["fabric", "neoforge"]));
    let (old_games, old_loaders) = (strings(&["1.20.1"]), strings(&["forge"]));
    let releases = [
        ReleaseFacts {
            games: &alpha_games,
            loaders: &alpha_loaders,
            stable: false,
        },
        ReleaseFacts {
            games: &stable_games,
            loaders: &stable_loaders,
            stable: true,
        },
        ReleaseFacts {
            games: &old_games,
            loaders: &old_loaders,
            stable: true,
        },
    ];
    assert_eq!(game_choices(&releases), ["26.3", "1.21.1", "1.20.1"]);
    // A pre-release never decides the default while a stable release exists.
    assert_eq!(default_game(&releases).as_deref(), Some("1.21.1"));
    assert_eq!(
        loader_choices(&releases, Some("1.21.1")),
        ["fabric", "neoforge"]
    );
    assert_eq!(loader_choices(&releases, Some("1.20.1")), ["forge"]);
    assert!(loader_choices(&releases, None).is_empty());
    assert_eq!(
        pick_release(&releases, Some("1.21.1"), Some("neoforge")),
        Some(1)
    );
    assert_eq!(
        pick_release(&releases, Some("26.3"), Some("fabric")),
        Some(0)
    );
    assert_eq!(pick_release(&releases, Some("1.21.1"), Some("forge")), None);
}

#[test]
fn environment_and_loader_tags_are_not_offered_as_game_versions() {
    let (games, loaders) = (
        strings(&["Client", "NeoForge", "1.21.1", "Server"]),
        strings(&["NeoForge"]),
    );
    let releases = [ReleaseFacts {
        games: &games,
        loaders: &loaders,
        stable: true,
    }];
    assert_eq!(game_choices(&releases), ["1.21.1"]);
    assert_eq!(default_game(&releases).as_deref(), Some("1.21.1"));
}

#[test]
fn game_versions_sort_by_number_and_leave_out_snapshots() {
    let games = strings(&[
        "1.21.9",
        "1.21.11",
        "1.20.5-Snapshot",
        "26.1",
        "1.21.10",
        "1.21",
    ]);
    let loaders = strings(&["fabric"]);
    let releases = [ReleaseFacts {
        games: &games,
        loaders: &loaders,
        stable: true,
    }];
    assert_eq!(
        game_choices(&releases),
        ["26.1", "1.21.11", "1.21.10", "1.21.9", "1.21"]
    );
}

#[test]
fn a_stable_release_wins_over_a_newer_pre_release_for_the_same_choice() {
    let (games, loaders) = (strings(&["1.21.1"]), strings(&["fabric"]));
    let releases = [
        ReleaseFacts {
            games: &games,
            loaders: &loaders,
            stable: false,
        },
        ReleaseFacts {
            games: &games,
            loaders: &loaders,
            stable: true,
        },
    ];
    assert_eq!(
        pick_release(&releases, Some("1.21.1"), Some("fabric")),
        Some(1)
    );
    let only_beta = [ReleaseFacts {
        games: &games,
        loaders: &loaders,
        stable: false,
    }];
    assert_eq!(
        pick_release(&only_beta, Some("1.21.1"), Some("fabric")),
        Some(0)
    );
}
