// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn home_dock_and_version_block_keep_their_original_metrics() {
    assert_eq!((DOCK_HEIGHT, DOCK_RADIUS), (px(84.), px(20.)));
    assert_eq!(
        (DOCK_START, DOCK_END, DOCK_STAT_GAP),
        (px(24.), px(20.), px(28.))
    );
    assert_eq!((STAT_VALUE_TEXT, STAT_VALUE_LINE), (px(32.), px(34.)));
    assert_eq!((VERSION_TEXT, VERSION_LINE), (px(128.), px(118.)));
    assert_eq!((WELL_SIZE, WELL_RADIUS), (px(32.), px(9.)));
}
