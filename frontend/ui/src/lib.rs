// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Axolotl-2.0 UI layer: design tokens and the component vocabulary the
//! frontend is allowed to use.
//!
//! Presentation comes from [GPUI Kit](https://gpui-kit.com) — its `gpui-base`
//! behaviour layer, its `gpui-component` styled components, and the Lucide
//! assets bundle. This crate re-exports and styles Kit controls
//! under one import path so the frontend never reaches into Kit internals, and
//! it owns the app-specific palette.
//!
//! Swapping the component system later means rewriting this crate alone.

mod asset_source;
mod card;
mod cart;
#[path = "cart/form.rs"]
mod cart_form;
#[path = "cart/checkout.rs"]
mod checkout;
mod controls;
mod discover;
#[path = "discover/capsule.rs"]
mod discover_capsule;
#[path = "discover/card.rs"]
mod discover_card;
#[path = "discover/markers.rs"]
mod discover_markers;
#[path = "discover/overlay.rs"]
mod discover_overlay;
#[path = "shell/drop_text.rs"]
mod drop_text;
mod feedback;
#[path = "palette/fonts.rs"]
pub mod fonts;
#[path = "shell/library.rs"]
pub mod library;
mod list;
mod list_content;
#[path = "shell/locale.rs"]
mod locale;
mod menu;
pub mod motion;
#[path = "motion/curves.rs"]
mod motion_tokens;
mod overlays;
#[path = "shell/page.rs"]
mod page;
#[path = "shell/page_scroll.rs"]
mod page_scroll;
mod palette;
#[path = "palette/colors.rs"]
mod palette_colors;
mod shell;
pub use drop_text::drop_window;
#[path = "palette/surfaces.rs"]
mod surfaces;
mod tokens;

/// Match compact controls when measuring adjacent content and placeholders.
pub use tokens::{COMPACT_BUTTON_HEIGHT, COMPACT_INLINE_GAP, SELECT_TEXT as COMPACT_TEXT};
#[path = "shell/workflow.rs"]
pub mod workflow;

// Enable the styled components' support for Base's observed elements in tests.
#[cfg(feature = "test-support")]
use gpui_component as _;

pub use asset_source::{
    CatalogMark, DesignIcon, LauncherAssets, LoaderMark, RoomMark, loader_mark,
};
pub use card::{
    card_art, card_body, card_footer, card_loader, gallery_badge, gallery_body, gallery_cover,
    gallery_favorite, instance_card, new_instance_card,
};
pub use cart::{
    cart_art, cart_caption, cart_header_action, cart_install_button, cart_instance_meta,
    cart_instance_selector, cart_list, cart_list_header, cart_list_title, cart_panel,
    cart_progress_row, cart_remove_button, cart_row, cart_row_name, cart_row_text, cart_section,
};
pub use cart_form::{
    NoteTone, cart_field, cart_field_trigger, cart_hint, cart_note, cart_pack_summary,
    cart_row_status,
};
pub use checkout::{
    CHECKOUT_MAX_WIDTH, CHECKOUT_SIDE_WIDTH, checkout_action, checkout_bar, checkout_card,
    checkout_close, checkout_columns, checkout_heading, checkout_note, checkout_page, checkout_row,
    checkout_row_name, checkout_state, checkout_summary, checkout_summary_line, checkout_target,
    checkout_title, checkout_total, checkout_value,
};
pub use controls::{
    Button, CheckboxState, QuietSwitch, Select, SelectEvent, SelectState, active_filter_button,
    active_select, add_button, code_block, code_tag, compact_secondary_button, compact_select,
    detail_header_surface, detail_header_title, detail_toolbar_surface, field_row,
    filled_icon_button, filter_button, glass_button, launch_button, outlined_button, play_button,
    prepend_icon_button, primary_button, quiet_checkbox, quiet_row_checkbox, quiet_tooltip,
    search_input, secondary_button, square_icon_button, text_input, tonal_button, toolbar_divider,
    toolbar_surface,
};
pub use controls::{choose_directory, choose_file};
pub use discover::{
    bare_search_input, captioned_rule, choice_trigger, file_action, kind_tab, kind_tabs,
    search_field, shortcut_hint, target_selector,
};
pub use discover_capsule::{
    CAPSULE_BOTTOM, CAPSULE_HEIGHT, capsule_art, capsule_count, capsule_next, capsule_rule,
    expand_from_capsule, selection_capsule, selection_sheet,
};
pub use discover_card::{
    card_action, card_action_shape, card_facts, card_summary, card_text, card_title,
    cover_fallback, instance_cover, project_badge, project_card, project_card_height,
    project_card_skeleton, project_cover, project_cover_height, project_icon_image, result_icon,
};
pub use discover_markers::{
    card_info, card_info_item, card_info_separator, card_loader_mark, card_source_mark, card_stat,
    card_status, installed_content_button,
};
pub use discover_overlay::{
    DRAWER_INSET, DRAWER_WIDTH, drawer_action, drawer_body, drawer_cover, drawer_footer,
    drawer_header, drawer_header_rule, drawer_icon, drawer_icon_button, drawer_name,
    drawer_release, drawer_rule, drawer_section, drawer_summary, preview_drawer,
};
pub use feedback::{
    ProgressState, QuietProgress, quiet_progress, quiet_toast, quiet_toast_action, skeleton_block,
    skeleton_group, skeleton_line,
};

pub use list::{
    ListColumn, ListRowKind, ListSort, list_action_spacer, list_actions, list_art, list_cell,
    list_group_header, list_group_toggle, list_header, list_header_cell, list_icon_button,
    list_primary, list_row, list_section_label, list_slot_icon, list_update_icon,
};
pub use list_content::{
    list_badge, list_description, list_game_version, list_loader, list_meta, list_meta_line,
    list_stat, list_stat_line, list_title, list_version,
};
pub use locale::{interface_locale, set_interface_locale};
pub use menu::{
    QuietFilterItem, QuietFilterMenu, QuietMenu, QuietMenuItem, quiet_dropdown,
    quiet_filter_dropdown,
};
pub use overlays::{
    ConfirmationKind, DIALOG_RING_ROOM, QuietDialog, dialog_smoke, open_quiet_confirmation,
    open_quiet_dialog, quiet_dialog_body, quiet_popover, quiet_popover_at, quiet_view_popover,
};
pub use page::{PageLayout, settings_disclosure, settings_transition};
pub use page_scroll::{PageScroll, page_scroll};
pub use palette::{NoticeColors, Palette, cover_fallback_background, warning_notice_colors};
pub use shell::{
    PAGE_RADIUS, QuietTabs, TITLE_BAR_HEIGHT, TagKind, TitleNavigation, breadcrumb,
    breadcrumb_item, category_chip, edge_tabs, folder_trail, home_account, home_backdrop,
    home_dock, home_dock_actions, home_stat, home_stats, home_version_block, home_version_loader,
    navigation_rail, navigation_tile, navigation_tile_with_art, shell_title_bar,
    shell_window_options, tag, title_account_capsule, title_count_badge, title_download_active,
    title_download_idle, title_popup, title_popup_detail, title_popup_detail_line,
    title_popup_empty, title_popup_footer, title_popup_header, title_popup_row,
    title_popup_row_name,
};
pub use surfaces::{DiscoverColors, SurfaceLevels, artwork_shadow, control_shadow, panel_shadow};

#[cfg(feature = "test-support")]
pub use gpui_kit::base::test_support::snapshots as accessibility_snapshots;

pub use gpui_kit::component::{
    ActiveTheme, Disableable, Icon, IconName, IndexPath, Placement, Sizable, Size, StyledExt,
    VirtualListScrollHandle, WindowExt,
    button::ButtonVariants,
    checkbox::Checkbox,
    dialog::{Dialog, DialogEntrance, DialogFooter},
    group_box::{GroupBox, GroupBoxVariants},
    h_flex,
    input::{
        Input, InputEvent, InputState, NumberInput, NumberInputEvent, StepAction, Textarea,
        TextareaState,
    },
    label::Label,
    link::Link,
    menu::{ContextMenuExt, PopupMenu, PopupMenuItem},
    notification::NotificationType,
    pagination::Pagination,
    progress::Progress,
    radio::{Radio, RadioGroup},
    resizable::{HandleEdge, resize_handle},
    scroll::{ScrollableElement, ScrollableMask, Scrollbar, ScrollbarMode},
    select::{SearchableVec, SelectDelegate, SelectItem},
    separator::Separator,
    sidebar::{Sidebar, SidebarMenu},
    skeleton::Skeleton,
    slider::{Slider, SliderEvent, SliderState},
    switch::Switch,
    tab::{Tab, TabBar},
    text::{MarkdownExtensions, MarkdownNode, TextView, TextViewState},
    tooltip::Tooltip,
    v_flex, v_virtual_list,
};
pub use gpui_kit::{self as kit, *};

/// Runs an update that returns a GPUI [`Task`] to completion on the test executor.
///
/// Production `open_window` is asynchronous. Test windows must still await the
/// returned task instead of detaching it, or a build failure becomes invisible.
#[cfg(feature = "test-support")]
#[macro_export]
macro_rules! test_window {
    ($app:expr, $update:expr) => {{
        let task = $app.update($update);
        while !task.is_ready() && $app.dispatcher.tick(false) {}
        $app.foreground_executor().block_on(task)
    }};
}

/// GPUI temporarily removes the window being updated from the app's window list.
/// Wait until it is back so its atlas also releases the image.
pub fn defer_drop_image(image: std::sync::Arc<RenderImage>, cx: &mut App) {
    cx.defer(move |cx| cx.drop_image(image, None));
}

/// Decodes the embedded application icon for the X11 window backend.
#[cfg(target_os = "linux")]
pub fn application_icon() -> std::sync::Arc<image::RgbaImage> {
    let png = include_bytes!("../../../packaging/icons/axolotl-launcher.png");
    let image = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .expect("decode the embedded Axolotl-2.0 icon");
    std::sync::Arc::new(image.into_rgba8())
}
