// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn optifine_is_the_only_additional_loader() {
    assert_eq!(ADJUNCT_KINDS, [LoaderKind::OptiFine]);
    assert!(is_adjunct(LoaderKind::OptiFine));
    for kind in LoaderKind::ALL {
        assert_eq!(is_adjunct(kind), kind == LoaderKind::OptiFine);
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
        assert!(supports_adjunct(primary, LoaderKind::OptiFine), "{primary}");
    }
    for primary in [LoaderKind::Quilt, LoaderKind::OptiFine] {
        assert!(
            !supports_adjunct(primary, LoaderKind::OptiFine),
            "{primary}"
        );
    }
    let pairs = LoaderKind::ALL.into_iter().flat_map(|primary| {
        LoaderKind::ALL
            .into_iter()
            .map(move |adjunct| (primary, adjunct))
    });
    for (primary, adjunct) in pairs {
        if adjunct != LoaderKind::OptiFine {
            assert!(!supports_adjunct(primary, adjunct), "{primary} {adjunct}");
        }
    }
}

#[test]
fn fabric_pairings_need_the_optifabric_companion() {
    assert!(optifabric_required(
        LoaderKind::Fabric,
        LoaderKind::OptiFine
    ));
    assert!(optifabric_required(
        LoaderKind::LegacyFabric,
        LoaderKind::OptiFine
    ));
    for primary in [
        LoaderKind::Forge,
        LoaderKind::NeoForge,
        LoaderKind::Quilt,
        LoaderKind::OptiFine,
    ] {
        assert!(
            !optifabric_required(primary, LoaderKind::OptiFine),
            "{primary}"
        );
    }
    assert!(!optifabric_required(LoaderKind::Fabric, LoaderKind::Fabric));
}
