// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn title_tools_share_one_height_inside_the_44px_bar() {
    assert_eq!(TOOL_HEIGHT, px(34.));
    assert_eq!(COUNT_LIMIT, 99);
    assert!(CAPSULE_AVATAR < TOOL_HEIGHT && COUNT_SIZE < TOOL_HEIGHT);
}
