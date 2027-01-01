// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::desktop::data::GameSelection;

fn forge_optifine() -> GameSelection {
    GameSelection::new("1.20.1")
        .with_loader("forge", Some("47.4.0".into()))
        .with_adjunct("optifine", None)
        .with_adjunct("optifabric", Some("322385".into()))
}

#[test]
fn creation_targets_carry_the_additional_loaders() {
    let game = forge_optifine();

    let target = InstallTarget::for_creation(&game).expect("target");

    let adjuncts = target.0.adjuncts().collect::<Vec<_>>();
    assert_eq!(adjuncts.len(), 1);
    assert_eq!(adjuncts[0].kind, axlauncher_spi::LoaderKind::OptiFine);
    assert_eq!(adjuncts[0].version, None);
}

#[test]
fn repair_targets_keep_only_the_primary_loader() {
    let game = forge_optifine();

    let target = InstallTarget::for_game(&game.0).expect("target");

    assert!(!target.0.has_adjuncts());
}

#[test]
fn a_creation_target_rejects_an_unsupported_adjunct() {
    let game = GameSelection::new("1.20.1")
        .with_loader("quilt", Some("0.20.0".into()))
        .with_adjunct("optifine", None);

    assert!(InstallTarget::for_creation(&game).is_none());
}
