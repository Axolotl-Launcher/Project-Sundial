// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn the_capsule_is_a_full_pill_around_a_shorter_next_step() {
    assert_eq!((CAPSULE_HEIGHT, CAPSULE_RADIUS), (px(64.), px(32.)));
    assert_eq!((NEXT_HEIGHT, NEXT_RADIUS), (px(40.), px(20.)));
    assert_eq!(CAPSULE_RADIUS * 2., CAPSULE_HEIGHT);
    assert!(NEXT_HEIGHT < CAPSULE_HEIGHT);
}
