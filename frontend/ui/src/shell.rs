// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod breadcrumb;
pub use breadcrumb::{breadcrumb, breadcrumb_item, folder_trail};
mod home;
mod indicators;
mod layout;
pub use layout::{NavigationFrame, NavigationLayout, TitleAccount};
mod tabs;
mod title_bar;
pub use title_bar::shell_title_bar;
mod title_popup;
mod title_tools;
mod top_navigation;
pub use top_navigation::TopNavigation;

pub use home::{
    home_account, home_backdrop, home_dock, home_dock_actions, home_stat, home_stats,
    home_version_block, home_version_loader,
};
pub use indicators::{
    TagKind, category_chip, edge_tabs, navigation_rail, navigation_tile, navigation_tile_with_art,
    tag,
};
pub use tabs::QuietTabs;
pub use title_popup::{
    title_popup, title_popup_detail, title_popup_detail_line, title_popup_empty,
    title_popup_footer, title_popup_header, title_popup_row, title_popup_row_name,
};
pub use title_tools::{
    title_account_capsule, title_count_badge, title_download_active, title_download_idle,
};

use std::sync::{Arc, LazyLock};

use gpui_kit::StyledImage as _;
use gpui_kit::base::InteractiveElementExt as _;
use gpui_kit::component::TitleBar;
use gpui_kit::prelude::FluentBuilder;

use crate::{
    ActiveTheme, AnyElement, App, Button, ButtonVariants, Decorations, Div, Entity, Icon, IconName,
    Image, ImageFormat, InteractiveElement, IntoElement, MouseButton, MouseMoveEvent,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, WindowControlArea,
    WindowOptions, div, h_flex, img, point, px,
};

pub const TITLE_BAR_HEIGHT: crate::Pixels = px(44.);
pub const PAGE_RADIUS: crate::Pixels = px(16.);
const TITLE_BAR_START: crate::Pixels = px(18.);
const TRAFFIC_LIGHT_INSET: crate::Pixels = px(80.);
const TRAFFIC_LIGHT_X: crate::Pixels = px(14.);
const TRAFFIC_LIGHT_Y: crate::Pixels = px(15.);
const CONTROL_WIDTH: crate::Pixels = px(46.);
const CONTROL_ICON: crate::Pixels = px(16.);
const TOOLS_GAP: crate::Pixels = px(10.);
const TOOLS_END: crate::Pixels = px(16.);
const BRAND_GAP: crate::Pixels = px(10.);
const BRAND_MARK_SIZE: crate::Pixels = px(28.);
const BRAND_TEXT: crate::Pixels = px(18.);
const BRAND_LINE: crate::Pixels = px(24.);

pub(crate) static BRAND_MARK: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../../../packaging/icons/axolotl-launcher.png").to_vec(),
    ))
});

pub fn shell_window_options(
    title: impl Into<SharedString>,
    options: WindowOptions,
) -> WindowOptions {
    let shell = TitleBar::window_options();
    WindowOptions {
        titlebar: shell.titlebar.map(|titlebar| crate::TitlebarOptions {
            title: Some(title.into()),
            traffic_light_position: Some(point(TRAFFIC_LIGHT_X, TRAFFIC_LIGHT_Y)),
            ..titlebar
        }),
        app_owns_titlebar_drag: shell.app_owns_titlebar_drag,
        window_decorations: client_decorations(),
        ..options
    }
}

pub fn window_content_size(window: &Window) -> crate::gpui::Size<crate::Pixels> {
    let mut size = window.viewport_size();
    if let Decorations::Client { tiling } = window.window_decorations() {
        let padding = gpui_kit::component::window_paddings(window);
        let border = crate::tokens::WINDOW_FRAME_BORDER;
        size.width -= padding.left
            + padding.right
            + border * (f32::from(!tiling.left) + f32::from(!tiling.right));
        size.height -= padding.top
            + padding.bottom
            + border * (f32::from(!tiling.top) + f32::from(!tiling.bottom));
    }
    size
}

fn client_decorations() -> Option<crate::WindowDecorations> {
    cfg!(target_os = "linux").then_some(crate::WindowDecorations::Client)
}

pub struct TitleNavigation {
    pub back: Option<Button>,
    pub trail: Div,
}

fn title_tools(tools: Vec<AnyElement>) -> Div {
    let has_tools = !tools.is_empty();
    h_flex()
        .h_full()
        .flex_shrink_0()
        .gap(TOOLS_GAP)
        .children(tools)
        .when(has_tools, |row| row.pr(TOOLS_END))
}

fn navigation_button(
    id: impl Into<crate::ElementId>,
    selected: bool,
    style: gpui_kit::component::button::ButtonCustomVariant,
) -> Button {
    Button::new(id)
        .custom(style)
        .toggled(selected)
        .p_0()
        .rounded(crate::tokens::NAV_RADIUS)
        .active(|style| style.opacity(crate::tokens::NAV_PRESS_OPACITY))
}

fn macos_fullscreen_controls(
    close_label: &'static str,
    exit_fullscreen_label: &'static str,
) -> Div {
    h_flex()
        .flex_shrink_0()
        .gap_1()
        .mr_3()
        .child(
            Button::new("shell-close")
                .ghost()
                .rounded_full()
                .icon(IconName::WindowClose)
                .accessibility_label(close_label)
                .tooltip(close_label)
                .on_click(|_, window, _| window.remove_window()),
        )
        .child(
            Button::new("shell-exit-fullscreen")
                .ghost()
                .rounded_full()
                .icon(IconName::WindowRestore)
                .accessibility_label(exit_fullscreen_label)
                .tooltip(exit_fullscreen_label)
                .on_click(|_, window, _| window.toggle_fullscreen()),
        )
}

fn drag_region(id: &'static str, dragging: &Entity<bool>, window: &Window) -> crate::Stateful<Div> {
    let client_decorated = matches!(window.window_decorations(), Decorations::Client { .. });
    let (press, motion, release) = (dragging.clone(), dragging.clone(), dragging.clone());
    h_flex()
        .id(id)
        .debug_selector(move || id.into())
        .when(cfg!(target_os = "linux"), |bar| {
            bar.on_double_click(|_, window, _| window.zoom_window())
        })
        .when(
            cfg!(target_os = "macos") && !window.is_fullscreen(),
            |bar| bar.on_double_click(|_, window, _| window.titlebar_double_click()),
        )
        .h_full()
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            let start = !window.default_prevented();
            press.update(cx, |dragging, _| *dragging = start);
        })
        .on_mouse_up(MouseButton::Left, move |_, _, cx| {
            release.update(cx, |dragging, _| *dragging = false);
        })
        .on_mouse_move(move |event: &MouseMoveEvent, window, cx| {
            let pressed = event.pressed_button == Some(MouseButton::Left);
            let start = motion.update(cx, |dragging, _| std::mem::take(dragging) && pressed);
            if start {
                window.start_window_move();
            }
        })
        .when(cfg!(target_os = "linux") && client_decorated, |region| {
            region.on_mouse_down(MouseButton::Right, |event, window, _| {
                window.show_window_menu(event.position);
            })
        })
}

fn brand_mark(
    brand: SharedString,
    room: Option<crate::Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let mut style = window.text_style();
    style.font_weight = crate::FontWeight::BOLD;
    let text = window.text_system().shape_line(
        brand.clone(),
        BRAND_TEXT,
        &[style.to_run(brand.len())],
        None,
    );
    let needed = TITLE_BAR_START
        + BRAND_MARK_SIZE
        + BRAND_GAP
        + text.width.ceil()
        + crate::tokens::NAV_TITLE_GUTTER;
    let show = room.is_none_or(|width| width >= needed);
    let reveal = layout::title_reveal("title-brand", show, window, cx);
    h_flex()
        .min_w_0()
        .gap(BRAND_GAP * reveal)
        .child(
            div()
                .debug_selector(|| "title-brand-logo".into())
                .size(BRAND_MARK_SIZE)
                .flex_shrink_0()
                .child(
                    img(BRAND_MARK.clone())
                        .size_full()
                        .object_fit(crate::ObjectFit::Contain),
                ),
        )
        .when(reveal > 0., |row| {
            row.child(
                layout::revealing_row(reveal)
                    .debug_selector(|| "title-brand-name".into())
                    .w(text.width.ceil() * reveal)
                    .whitespace_nowrap()
                    .text_size(BRAND_TEXT)
                    .line_height(BRAND_LINE)
                    .font_weight(crate::FontWeight::BOLD)
                    .text_color(cx.theme().foreground)
                    .child(brand),
            )
        })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Control {
    Minimize,
    Maximize,
    Restore,
    Close,
}

impl Control {
    fn icon(self) -> IconName {
        match self {
            Self::Minimize => IconName::WindowMinimize,
            Self::Maximize => IconName::WindowMaximize,
            Self::Restore => IconName::WindowRestore,
            Self::Close => IconName::WindowClose,
        }
    }

    fn area(self) -> WindowControlArea {
        match self {
            Self::Minimize => WindowControlArea::Min,
            Self::Maximize | Self::Restore => WindowControlArea::Max,
            Self::Close => WindowControlArea::Close,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Minimize => "shell-minimize",
            Self::Maximize => "shell-maximize",
            Self::Restore => "shell-restore",
            Self::Close => "shell-close",
        }
    }
}

fn caption_buttons(window: &Window) -> Option<impl Iterator<Item = Control>> {
    if cfg!(target_os = "macos") {
        return None;
    }
    let server_decorated = !matches!(window.window_decorations(), Decorations::Client { .. });
    if cfg!(target_os = "linux") && server_decorated {
        return None;
    }
    let supported = window.window_controls();
    let maximize = if window.is_maximized() {
        Control::Restore
    } else {
        Control::Maximize
    };
    let controls = [
        supported.minimize.then_some(Control::Minimize),
        supported.maximize.then_some(maximize),
        Some(Control::Close),
    ];
    Some(controls.into_iter().flatten())
}

fn window_controls(window: &Window, cx: &App) -> Option<AnyElement> {
    let controls = caption_buttons(window)?;
    Some(
        h_flex()
            .h_full()
            .flex_shrink_0()
            .children(controls.map(|control| caption_button(control, cx)))
            .into_any_element(),
    )
}

fn caption_button(control: Control, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (hover_bg, hover_fg) = if control == Control::Close {
        (theme.danger, theme.danger_foreground)
    } else {
        (theme.secondary_hover, theme.secondary_foreground)
    };
    let tone = crate::rgb(crate::Palette::active(cx).icon_button_foreground);
    div()
        .id(control.id())
        .group(control.id())
        .debug_selector(move || control.id().into())
        .flex()
        .items_center()
        .justify_center()
        .w(CONTROL_WIDTH)
        .h_full()
        .flex_shrink_0()
        .text_color(tone)
        .when(cfg!(target_os = "windows"), |button| {
            button.window_control_area(control.area())
        })
        .when(cfg!(target_os = "linux"), |button| {
            button
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    match control {
                        Control::Minimize => window.minimize_window(),
                        Control::Maximize | Control::Restore => window.zoom_window(),
                        Control::Close => window.remove_window(),
                    }
                })
        })
        .child(
            h_flex()
                .size(crate::BUTTON_HEIGHT)
                .rounded_full()
                .justify_center()
                .group_hover(control.id(), move |style| {
                    style.bg(hover_bg).text_color(hover_fg)
                })
                .child(Icon::new(control.icon()).size(CONTROL_ICON)),
        )
        .into_any_element()
}

#[cfg(test)]
#[path = "../../../tests/frontend/ui/src/shell.rs"]
mod tests;
