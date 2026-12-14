// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn the_target_grows_with_its_name_up_to_the_reference_width() {
    assert_eq!(TARGET_MAX_WIDTH, px(320.));
    assert_eq!((SEARCH_HEIGHT, SEARCH_RADIUS), (px(52.), px(16.)));
    // The source trigger and the target art sit inside the search band.
    assert!(SOURCE_HEIGHT + SEARCH_INSET * 2. <= SEARCH_HEIGHT);
    assert!(TARGET_ART < SEARCH_HEIGHT);
}
