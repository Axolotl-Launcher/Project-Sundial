// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn grid_cards_follow_the_reference_metrics() {
    assert_eq!((CARD_RADIUS, CARD_INSET), (px(19.), px(6.)));
    assert_eq!((COVER_HEIGHT, COVER_RADIUS), (px(158.), px(14.)));
    assert_eq!(
        (BADGE_SIZE, BADGE_RADIUS, BADGE_RING),
        (px(60.), px(16.), px(3.))
    );
    assert_eq!((PILL_HEIGHT, PILL_RADIUS), (px(36.), px(18.)));
}

#[test]
fn the_icon_and_action_straddle_the_cover_edge() {
    let cover_bottom = CARD_INSET + COVER_HEIGHT;
    let badge_top = cover_bottom - BADGE_OVERLAP;
    assert!(badge_top < cover_bottom && badge_top + BADGE_SIZE > cover_bottom);
    // The text starts below the part of the icon that hangs under the cover.
    assert!(CARD_BODY_TOP >= BADGE_SIZE - BADGE_OVERLAP);
    let pill_top = cover_bottom - PILL_HEIGHT / 2. - PILL_BOTTOM;
    assert!(pill_top < cover_bottom && pill_top + PILL_HEIGHT > cover_bottom);
}
