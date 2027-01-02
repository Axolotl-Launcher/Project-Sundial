// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn patterns_normalize_registry_ids_legacy_codes_and_categories() {
    assert_eq!(
        normalize_banner_pattern("stripe_bottom"),
        Some(BannerPattern::StripeBottom)
    );
    assert_eq!(
        normalize_banner_pattern(" MINECRAFT:Stripe_Bottom "),
        Some(BannerPattern::StripeBottom)
    );
    assert_eq!(
        normalize_banner_pattern("bs"),
        Some(BannerPattern::StripeBottom)
    );
    assert_eq!(
        normalize_banner_pattern("cbo"),
        Some(BannerPattern::CurlyBorder)
    );
    assert_eq!(normalize_banner_pattern("unknown"), None);
    assert_eq!(BANNER_PATTERN_CATEGORIES.len(), 8);
    assert_eq!(
        patterns_in_category(BannerPatternCategory::Base),
        vec![BannerPattern::Base]
    );
    assert_eq!(
        pattern_definition(BannerPattern::Flow).since,
        Some("1.20.5")
    );
    assert_eq!(
        pattern_definition(BannerPattern::Creeper).pattern_item,
        Some("minecraft:creeper_banner_pattern")
    );
    assert_eq!(
        pattern_definition(BannerPattern::StripeBottom).pattern_item,
        None
    );
    assert_eq!(MAX_BANNER_LAYERS, 6);
}
