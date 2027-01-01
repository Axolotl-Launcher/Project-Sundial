// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs;

use super::*;
use crate::profile::{Profile, read, save};
use crate::test_support::TempRoot;

#[test]
fn additional_loaders_round_trip_with_the_game() {
    let temp = TempRoot::new();
    let directory = temp.path().join("forge-optifine");
    let game = Game::new("1.20.1")
        .with_loader("forge", Some("47.4.0".into()))
        .with_adjunct("optifine", Some("HD_U_I6".into()))
        .with_adjunct("optifabric", Some("322385".into()));
    let profile = Profile::new("Forge Optimized", Some(game));

    save(&directory, &profile).expect("save");
    let loaded = read(&directory).expect("read").expect("present");
    let game = loaded.game.expect("game");
    let adjuncts = game.adjuncts();

    assert_eq!(adjuncts.len(), 2);
    assert_eq!(adjuncts[0].kind, "optifine");
    assert_eq!(adjuncts[0].version.as_deref(), Some("HD_U_I6"));
    assert_eq!(adjuncts[1].kind, "optifabric");
    assert_eq!(adjuncts[1].version.as_deref(), Some("322385"));
}

#[test]
fn a_game_without_additional_loaders_omits_the_field() {
    let temp = TempRoot::new();
    let directory = temp.path().join("vanilla");
    let profile = Profile::new("Vanilla", Some(Game::new("1.20.1")));

    save(&directory, &profile).expect("save");
    let path = axlauncher_storage::DirectoryDocument::Profile.path(&directory);
    let raw = fs::read(path).expect("read");
    let written: serde_json::Value = serde_json::from_slice(&raw).expect("json");

    assert!(written["game"].get("adjuncts").is_none());
}
