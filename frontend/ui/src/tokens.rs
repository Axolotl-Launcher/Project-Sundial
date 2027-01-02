// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{BoxShadow, FontWeight, Pixels, point, px, rgba};

pub(crate) mod list;

pub const PAGE_RADIUS: Pixels = px(16.);
pub const CARD_RADIUS: Pixels = px(20.);
pub const LIST_ROW_RADIUS: Pixels = px(14.);
pub(super) const APPEARANCE_CHOICE_WIDTH: Pixels = px(84.);
pub(super) const APPEARANCE_SAMPLE_HEIGHT: Pixels = px(44.);
pub(super) const APPEARANCE_SAMPLE_RADIUS: Pixels = px(8.);
pub(super) const CONTROL_RADIUS: Pixels = px(18.);
pub(super) const ACTION_HEIGHT: Pixels = px(40.);
pub(super) const ACTION_RADIUS: Pixels = px(20.);
pub(super) const FOCUS_WIDTH: Pixels = px(2.);
pub const CONTROL_HEIGHT: Pixels = px(36.);
pub const TOOLBAR_GAP: Pixels = px(8.);
pub const LAYOUT_INSET: Pixels = px(3.);
pub const PINNED_COVER_RADIUS: Pixels = px(14.);
pub const HOME_PICKER_SIDE: Pixels = px(44.);
pub const HOME_BADGE_SIDE: Pixels = px(82.);
pub(super) const DOWNLOAD_RING_ICON: Pixels = px(14.);
pub const COMPACT_BUTTON_HEIGHT: Pixels = CONTROL_HEIGHT;
pub(super) const SMALL_BUTTON_HEIGHT: Pixels = CONTROL_HEIGHT;
pub(super) const SMALL_BUTTON_RADIUS: Pixels = CONTROL_RADIUS;
pub(super) const PLAY_BUTTON_HEIGHT: Pixels = px(56.);
pub(super) const PLAY_BUTTON_WIDTH: Pixels = px(208.);
pub(super) const PLAY_BUTTON_RADIUS: Pixels = px(28.);
pub(super) const GLASS_HEIGHT: Pixels = CONTROL_HEIGHT;
pub(super) const GLASS_RADIUS: Pixels = CONTROL_RADIUS;
pub(super) const SELECT_HEIGHT: Pixels = CONTROL_HEIGHT;
pub(super) const SELECT_CHEVRON_SIZE: Pixels = px(14.);
pub(super) const SELECT_GAP: Pixels = px(5.);
pub(super) const SEGMENT_ICON_SIZE: Pixels = px(15.);
pub const COMPACT_INLINE_GAP: Pixels = px(6.);
pub(super) const SWITCH_WIDTH: Pixels = px(34.);
pub(super) const SWITCH_HEIGHT: Pixels = px(20.);
pub(super) const SWITCH_THUMB: Pixels = px(16.);
pub(super) const SWITCH_INSET: Pixels = px(2.);
pub(super) const SWITCH_ON_THUMB: &str = "#FFFFFF";
pub(super) const CHECKBOX_RADIUS: Pixels = px(5.);
pub(super) const TAG_RADIUS: Pixels = px(14.);
pub(super) const TAG_HEIGHT: Pixels = px(28.);
pub(super) const TAG_TEXT: Pixels = px(12.);
pub(super) const TAG_INSET: Pixels = px(7.);
pub(super) const TAG_SOURCE_WIDTH: Pixels = px(66.);
pub(super) const TAG_SOURCE_BOTTOM_INSET: Pixels = px(2.);
pub(super) const CHIP_COUNT_LINE: Pixels = px(16.);
pub(super) const TAG_COUNT_FONT_FAMILY: &str = "JetBrains Mono";
pub(super) const NAV_WIDTH: Pixels = px(60.);
pub(super) const NAV_HEIGHT: Pixels = px(50.);
pub(super) const NAV_RADIUS: Pixels = px(12.);
pub(super) const EDGE_TABS_RADIUS: Pixels = px(14.);
pub(super) const NAV_ICON_SIZE: Pixels = px(20.);
pub(super) const NAV_GAP: Pixels = px(2.);
pub(super) const NAV_COMPACT_SIDE: Pixels = px(44.);
pub(super) const NAV_TITLE_PATH_MIN: Pixels = px(48.);
pub(super) const NAV_TITLE_ICON: Pixels = px(18.);
pub(super) const NAV_UNDERLINE: Pixels = px(3.);
pub(super) const NAV_PRESS_OPACITY: f32 = 0.72;
pub(super) const NAV_ICON_CLEARANCE: Pixels = px(2.);
pub(super) const NAV_TEXT_OFFSET: Pixels = px(2.);
pub(super) const NAV_DIVIDER: Pixels = px(10.);
pub(super) const NAV_DIVIDER_HEIGHT: Pixels = px(17.);
pub(super) const NAV_TITLE_GUTTER: Pixels = px(8.);
pub(super) const WINDOW_FRAME_BORDER: Pixels = px(1.);
pub(super) const NAV_TITLE_TOOL_GAP: Pixels = px(6.);
pub(super) const NAV_TITLE_MIN_DRAG: Pixels = px(54.);
pub(super) const NAV_COLUMN_MIN: Pixels = px(32.);
pub(super) const NAV_CAPTION_SMALL: Pixels = px(12.);
pub(super) const SETTINGS_ICON_MIN_WIDTH: Pixels = px(600.);
pub(super) const SHELL_INSET: Pixels = px(6.);
pub(super) const SIDEBAR_TOP: Pixels = px(10.);
pub(super) const SIDEBAR_BOTTOM: Pixels = px(12.);
pub(super) const SIDEBAR_GROUP_GAP: Pixels = px(6.);
pub(super) const SIDEBAR_SPACER_MIN: Pixels = px(8.);
pub(super) const TAB_HEIGHT: Pixels = px(38.);
pub(super) const TAB_BAR_HEIGHT: Pixels = px(42.);
pub(super) const CONTROL_TEXT: Pixels = px(14.);
pub(super) const CONTROL_LINE: Pixels = px(20.);
pub(super) const INPUT_WEIGHT: FontWeight = FontWeight::MEDIUM;
pub const SELECT_TEXT: Pixels = px(13.);
pub(super) const SELECT_LINE: Pixels = px(18.);
pub(super) const SELECT_WEIGHT: FontWeight = FontWeight::SEMIBOLD;
pub(super) const ACTION_WEIGHT: FontWeight = FontWeight::BOLD;

pub(super) const DIALOG_WIDTH: Pixels = px(480.);
pub(super) const DIALOG_RADIUS: Pixels = px(20.);
pub(super) const POPUP_RADIUS: Pixels = px(14.);
pub(super) const TOAST_WIDTH: Pixels = px(360.);
pub(super) const MENU_WIDTH: Pixels = px(224.);
pub(super) const MENU_PADDING: Pixels = px(6.);
pub(super) const MENU_ITEM_HEIGHT: Pixels = px(34.);
pub(super) const MENU_ART_ROW_HEIGHT: Pixels = px(44.);
pub(super) const MENU_ITEM_RADIUS: Pixels = px(8.);
pub(super) const MENU_ITEM_INSET: Pixels = px(10.);
pub(super) const MENU_SECTION_HEIGHT: Pixels = px(26.);
pub(super) const MENU_SECTION_TOP: Pixels = px(4.);
pub(super) const MENU_SECTION_LINE: Pixels = px(16.);
pub(super) const MENU_SEPARATOR_X: Pixels = px(8.);
pub(super) const MENU_SEPARATOR_Y: Pixels = px(6.);
pub(super) const MENU_ICON_SIZE: Pixels = px(16.);
pub(super) const MENU_CHECK_SIZE: Pixels = px(15.);
pub(super) const MENU_FILTER_WIDTH: Pixels = px(248.);
pub(super) const MENU_PICKER_WIDTH: Pixels = px(288.);
pub(super) const MENU_PICKER_ROW_HEIGHT: Pixels = px(56.);
pub(super) const MENU_PICKER_TEXT_GAP: Pixels = px(4.);
pub(super) const MENU_PICKER_ICON_WELL: Pixels = px(32.);
pub(super) const MENU_PICKER_ICON_RADIUS: Pixels = px(9.);
pub(super) const MENU_PICKER_ICON_SIZE: Pixels = px(22.);
pub(super) const MENU_PICKER_ROW_START: Pixels = px(8.);
pub(super) const MENU_PICKER_SUBTITLE_LINE: Pixels = px(16.);
pub(super) const MENU_SEARCH_INSET: Pixels = px(2.);
pub(super) const MENU_SEARCH_GAP: Pixels = px(10.);
pub(super) const MENU_SEARCH_ICON_SIZE: Pixels = px(15.);
pub(super) const MENU_FILTER_ACTION_TEXT: Pixels = px(12.);
pub(super) const MENU_FILTER_FOOTER_HEIGHT: Pixels = px(36.);
pub(super) const MENU_FILTER_FOOTER_X: Pixels = px(4.);
pub(super) const MENU_FILTER_FOOTER_Y: Pixels = px(2.);
pub(super) const MENU_CHECKBOX_SIZE: Pixels = px(16.);
pub(super) const MENU_CHECKBOX_TICK: Pixels = px(11.);
pub(super) const PROGRESS_HEIGHT: Pixels = px(6.);

pub(super) const BUTTON_START: Pixels = px(12.);
pub(super) const BUTTON_END: Pixels = px(14.);
pub(super) const INPUT_START: Pixels = px(12.);
pub(super) const INPUT_END: Pixels = px(8.);
pub(super) const INPUT_GAP: Pixels = px(10.);
pub(super) const SELECT_START: Pixels = px(10.);
pub(super) const SELECT_END: Pixels = px(8.);

pub(crate) fn shadow_offset(
    color: u32,
    y_offset: Pixels,
    blur_radius: Pixels,
    inset: bool,
) -> BoxShadow {
    BoxShadow {
        color: rgba(color).into(),
        offset: point(px(0.), y_offset),
        blur_radius,
        spread_radius: px(0.),
        inset,
    }
}
