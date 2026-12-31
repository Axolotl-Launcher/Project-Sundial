// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::{
    content::{ResourceKind, UnresolvedReason},
    settings::LauncherLanguage,
};

use super::*;

#[test]
fn every_review_heading_and_reason_has_copy_in_both_languages() {
    let kinds = [
        ResourceKind::Mod,
        ResourceKind::ResourcePack,
        ResourceKind::ShaderPack,
        ResourceKind::DataPack,
    ];
    let reasons = [
        UnresolvedReason::MinecraftVersion,
        UnresolvedReason::Loader,
        UnresolvedReason::NoCompatibleVersion,
        UnresolvedReason::ProjectUnavailable,
        UnresolvedReason::ManualOnly,
        UnresolvedReason::Catalog,
    ];
    let keys: Vec<_> = kinds
        .into_iter()
        .map(super::super::summary::selected_key)
        .chain(
            reasons
                .into_iter()
                .map(super::super::unresolved::unresolved_key),
        )
        .collect();
    let unique: BTreeSet<_> = keys.iter().collect();
    assert_eq!(
        unique.len(),
        keys.len(),
        "each heading and reason reads differently"
    );
    for language in [
        LauncherLanguage::English,
        LauncherLanguage::SimplifiedChinese,
    ] {
        for &key in &keys {
            assert_ne!(crate::i18n::text(language, key), key, "{key} has no copy");
        }
    }
}
