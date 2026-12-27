// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! List row, group header and column header tokens.

use crate::{FontWeight, Pixels, px};

pub(crate) const INSTANCE_HEIGHT: Pixels = px(72.);
pub(crate) const CONTENT_HEIGHT: Pixels = px(60.);
pub(crate) const RESOURCE_MIN_HEIGHT: Pixels = px(106.);
pub(crate) const GROUP_HEIGHT: Pixels = px(48.);
pub(crate) const GROUP_TOP: Pixels = px(8.);
pub(crate) const GROUP_START: Pixels = px(22.);
pub(crate) const GROUP_END: Pixels = px(28.);
pub(crate) const GROUP_GAP: Pixels = px(10.);
pub(crate) const GROUP_CHEVRON: Pixels = px(14.);
pub(crate) const GROUP_ACTION: Pixels = px(28.);
pub(crate) const SECTION_HEIGHT: Pixels = px(42.);
pub(crate) const SECTION_TOP: Pixels = px(16.);
pub(crate) const SECTION_BOTTOM: Pixels = px(10.);
pub(crate) const SECTION_GAP: Pixels = px(12.);
pub(crate) const SECTION_START: Pixels = px(24.);
pub(crate) const HEADER_HEIGHT: Pixels = px(36.);
pub(crate) const HEADER_TEXT: Pixels = px(11.);
pub(crate) const HEADER_LINE: Pixels = px(14.);
pub(crate) const HEADER_WEIGHT: FontWeight = FontWeight::BOLD;
pub(crate) const HEADER_SORT_ICON: Pixels = px(12.);

pub(crate) const INSTANCE_INSET: Pixels = px(28.);
pub(crate) const INSTANCE_GAP: Pixels = px(16.);
pub(crate) const CONTENT_START: Pixels = px(20.);
pub(crate) const CONTENT_END: Pixels = px(24.);
pub(crate) const CONTENT_GAP: Pixels = px(14.);
pub(crate) const RESOURCE_INSET_Y: Pixels = px(12.);

pub(crate) const ART_INSTANCE: Pixels = px(44.);
pub(crate) const ART_CONTENT: Pixels = px(40.);
pub(crate) const ART_RESOURCE: Pixels = px(52.);
pub(crate) const ART_RADIUS: Pixels = px(10.);
pub(crate) const ART_LARGE_RADIUS: Pixels = px(12.);

pub(crate) const TITLE_TEXT: Pixels = px(14.);
pub(crate) const TITLE_LINE: Pixels = px(20.);
pub(crate) const TITLE_LARGE_TEXT: Pixels = px(15.);
pub(crate) const TITLE_LARGE_LINE: Pixels = px(21.);
pub(crate) const RESOURCE_TITLE_LINE: Pixels = px(22.);
pub(crate) const TITLE_GAP: Pixels = px(6.);
pub(crate) const RESOURCE_TAG_GAP: Pixels = px(8.);
pub(crate) const CONTENT_TITLE_GAP: Pixels = px(2.);
pub(crate) const META_TEXT: Pixels = px(12.);
pub(crate) const META_LINE: Pixels = px(16.);
pub(crate) const META_ICON: Pixels = px(12.);
pub(crate) const META_GAP: Pixels = px(5.);
pub(crate) const META_GROUP_GAP: Pixels = px(10.);
pub(crate) const STAT_GROUP_GAP: Pixels = px(16.);
pub(crate) const VALUE_TEXT: Pixels = px(13.);
pub(crate) const VALUE_LINE: Pixels = px(18.);
pub(crate) const LABEL_ICON: Pixels = px(14.);
pub(crate) const LABEL_GAP: Pixels = px(7.);
pub(crate) const BADGE_HEIGHT: Pixels = px(18.);
pub(crate) const BADGE_TEXT: Pixels = px(10.);
pub(crate) const BADGE_INSET: Pixels = px(6.);

pub(crate) const VERSION_COLUMN: Pixels = px(250.);
pub(crate) const CONTENT_ACTIONS: Pixels = px(180.);
pub(crate) const LOADER_COLUMN: Pixels = px(120.);
pub(crate) const GAME_VERSION_COLUMN: Pixels = px(196.);
pub(crate) const INSTANCE_ACTIONS: Pixels = px(192.);
pub(crate) const ACTION_GAP: Pixels = px(4.);
pub(crate) const INSTANCE_ACTION_GAP: Pixels = px(2.);
pub(crate) const ACTION_SIZE: Pixels = px(30.);
pub(crate) const ACTION_ICON: Pixels = px(15.);
pub(crate) const INSTANCE_ACTION_SIZE: Pixels = px(34.);
pub(crate) const INSTANCE_ACTION_ICON: Pixels = px(16.);
pub(crate) const ACTION_RADIUS: Pixels = px(9.);

pub(crate) struct ListColors {
    pub(crate) odd: u32,
    pub(crate) even: u32,
    pub(crate) selected: u32,
    pub(crate) rule: u32,
    pub(crate) section_rule: u32,
    pub(crate) update: u32,
}

pub(crate) const DARK: ListColors = ListColors {
    odd: 0x1E2230,
    even: 0x202330,
    selected: 0x293046,
    rule: 0x2E3446FF,
    section_rule: 0xCBD3E61C,
    update: 0x72DBAF,
};

pub(crate) const LIGHT: ListColors = ListColors {
    odd: 0xFFFFFF,
    even: 0xFAFAFC,
    selected: 0xFFF6F9,
    rule: 0xEBECEFFF,
    section_rule: 0x1919291B,
    update: 0x097953,
};
