// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn the_target_grows_with_its_name_up_to_the_reference_width() {
    assert_eq!(TARGET_MAX_WIDTH, px(320.));
    assert_eq!((SEARCH_HEIGHT, SEARCH_RADIUS), (px(52.), px(16.)));
    assert_eq!(KIND_HEIGHT, KIND_RADIUS * 2.);
    assert!(TARGET_ART < SEARCH_HEIGHT);
}
