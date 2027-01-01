// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::patterns::patterns_in_category;

#[test]
fn bundled_mask_asset_loads_without_errors() {
    let masks = load_masks().unwrap();
    assert_eq!(masks.len(), 42);
    assert!(masks.values().all(|alpha| alpha.len() == MASK_LEN));
}

#[test]
fn every_pattern_has_a_full_face_mask_except_base() {
    assert_eq!(pattern_mask(BannerPattern::Base), None);
    for pattern in crate::patterns::BANNER_PATTERN_CATEGORIES
        .into_iter()
        .flat_map(patterns_in_category)
        .filter(|pattern| *pattern != BannerPattern::Base)
    {
        let mask = pattern_mask(pattern).unwrap_or_else(|| panic!("missing mask for {pattern:?}"));
        assert_eq!(mask.len(), MASK_LEN);
    }
    let border = pattern_mask(BannerPattern::Border).unwrap();
    assert!(border[0] > 0);
    assert_eq!(border[20 * 20 + 10], 0);
}
