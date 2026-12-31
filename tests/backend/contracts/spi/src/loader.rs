// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn every_kind_round_trips_through_its_spelling() {
    for kind in LoaderKind::ALL {
        assert_eq!(LoaderKind::parse(kind.as_str()), Some(kind));
    }
}

#[test]
fn a_spelling_is_read_regardless_of_case_and_space() {
    assert_eq!(LoaderKind::parse("  NeoForge "), Some(LoaderKind::NeoForge));
    assert_eq!(LoaderKind::parse("FABRIC"), Some(LoaderKind::Fabric));
}

#[test]
fn an_unknown_spelling_is_absent_rather_than_a_guess() {
    assert_eq!(LoaderKind::parse("liteloader"), None);
    assert_eq!(LoaderKind::parse(""), None);
}

#[test]
fn a_kind_reads_as_its_stored_spelling() {
    assert_eq!(LoaderKind::OptiFine.to_string(), "optifine");
}

#[test]
fn optifine_is_the_only_additional_loader() {
    assert_eq!(LoaderKind::ADJUNCTS, [LoaderKind::OptiFine]);
    assert!(LoaderKind::OptiFine.is_adjunct());
    for kind in LoaderKind::ALL {
        assert_eq!(kind.is_adjunct(), kind == LoaderKind::OptiFine);
    }
}

#[test]
fn additional_loaders_follow_the_primary_loader_matrix() {
    for primary in [
        LoaderKind::Forge,
        LoaderKind::NeoForge,
        LoaderKind::Fabric,
        LoaderKind::LegacyFabric,
    ] {
        assert!(primary.supports_adjunct(LoaderKind::OptiFine), "{primary}");
    }
    for primary in [LoaderKind::Quilt, LoaderKind::OptiFine] {
        assert!(!primary.supports_adjunct(LoaderKind::OptiFine), "{primary}");
    }
    let pairs = LoaderKind::ALL.into_iter().flat_map(|primary| {
        LoaderKind::ALL
            .into_iter()
            .map(move |adjunct| (primary, adjunct))
    });
    for (primary, adjunct) in pairs {
        if adjunct != LoaderKind::OptiFine {
            assert!(!primary.supports_adjunct(adjunct), "{primary} {adjunct}");
        }
    }
}

#[test]
fn fabric_pairings_need_the_optifabric_companion() {
    assert!(LoaderKind::Fabric.optifabric_required(LoaderKind::OptiFine));
    assert!(LoaderKind::LegacyFabric.optifabric_required(LoaderKind::OptiFine));
    for primary in [
        LoaderKind::Forge,
        LoaderKind::NeoForge,
        LoaderKind::Quilt,
        LoaderKind::OptiFine,
    ] {
        assert!(
            !primary.optifabric_required(LoaderKind::OptiFine),
            "{primary}"
        );
    }
    assert!(!LoaderKind::Fabric.optifabric_required(LoaderKind::Fabric));
}
