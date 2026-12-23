// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The launcher window shell draws its own title bar on the chrome surface.
//!
//! The platforms differ in who draws the window controls:
//!
//! - macOS draws its traffic lights at the start edge. The bar leaves room
//!   for them and centers them on its height. In fullscreen the bar supplies
//!   its own close and exit fullscreen controls.
//! - Windows hit-tests the drawn caption buttons natively, through their
//!   window control areas.
//! - Linux requests client decorations. When the compositor grants them,
//!   the bar draws its own controls and offers the window menu. When it
//!   keeps server decorations, its own bar is the window's only set of
//!   controls.

mod breadcrumb;
pub use breadcrumb::{breadcrumb, breadcrumb_item, folder_trail};
mod home;
mod indicators;
mod tabs;
mod title_popup;
mod title_tools;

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
/// Corner where the page surface meets the title bar and navigation rail.
pub const PAGE_RADIUS: crate::Pixels = px(10.);
const TITLE_BAR_START: crate::Pixels = px(18.);
/// Room the macOS traffic lights take at the start of the bar.
const TRAFFIC_LIGHT_INSET: crate::Pixels = px(80.);
/// Places the traffic lights on the 44px bar's center line.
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

/// Window options in which the shell, not the system, draws the title bar.
///
/// `title` stays the window's name for the task bar and window switchers.
/// Linux asks for client decorations; a compositor that refuses keeps its own
/// decorations, and the shell then omits its window controls.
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

/// Linux is the only platform where an application chooses its decorations.
fn client_decorations() -> Option<crate::WindowDecorations> {
    cfg!(target_os = "linux").then_some(crate::WindowDecorations::Client)
}

pub struct TitleNavigation {
    pub back: Option<Button>,
    pub trail: Div,
}

/// Builds the 44px title bar with the brand mark and name and the window controls.
///
/// `tools` sit before the window controls, in reading order.
pub fn shell_title_bar(
    brand: impl Into<SharedString>,
    navigation: TitleNavigation,
    tools: Vec<AnyElement>,
    close_label: &'static str,
    exit_fullscreen_label: &'static str,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let is_macos = cfg!(target_os = "macos");
    let macos_fullscreen = is_macos && window.is_fullscreen();
    // AppKit can reveal its traffic lights even while the window is in fullscreen.
    let start_inset = if is_macos {
        TRAFFIC_LIGHT_INSET
    } else {
        TITLE_BAR_START
    };
    let dragging = window.use_keyed_state("shell-title-bar-drag", cx, |_, _| false);
    // A client-decorated Linux window rounds its corners; the bar must follow them.
    let radii = gpui_kit::component::window_corner_radii(window, cx);
    h_flex()
        .id("shell-title-bar")
        .rounded_tl(radii.top_left)
        .rounded_tr(radii.top_right)
        .w_full()
        .h(TITLE_BAR_HEIGHT)
        .flex_shrink_0()
        .bg(cx.theme().title_bar)
        .pl(start_inset)
        .when(macos_fullscreen, |bar| {
            bar.child(macos_fullscreen_controls(
                close_label,
                exit_fullscreen_label,
            ))
        })
        .when_some(navigation.back, |bar, back| {
            bar.child(back.flex_shrink_0().mr_2())
        })
        .child(
            drag_region("shell-title-bar-brand", &dragging, window)
                .flex_shrink_0()
                .child(brand_mark(brand, cx)),
        )
        .child(title_path(navigation.trail, cx))
        .child(
            drag_region("shell-title-bar-drag", &dragging, window)
                .min_w(px(54.))
                .flex_1(),
        )
        .child(title_tools(
            tools,
            window_controls(window, cx).is_some(),
            cx,
        ))
        .children(window_controls(window, cx))
}

/// The trailing tools, closed by a divider when caption buttons follow them.
fn title_tools(tools: Vec<AnyElement>, before_controls: bool, cx: &App) -> Div {
    let has_tools = !tools.is_empty();
    h_flex()
        .h_full()
        .flex_shrink_0()
        .gap(TOOLS_GAP)
        .children(tools)
        .when(has_tools, |row| row.pr(TOOLS_END))
        .when(has_tools && before_controls, |row| {
            row.child(div().w(px(1.)).h(px(16.)).bg(cx.theme().border))
        })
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
                .icon(IconName::WindowClose)
                .accessibility_label(close_label)
                .tooltip(close_label)
                .on_click(|_, window, _| window.remove_window()),
        )
        .child(
            Button::new("shell-exit-fullscreen")
                .ghost()
                .icon(IconName::WindowRestore)
                .accessibility_label(exit_fullscreen_label)
                .tooltip(exit_fullscreen_label)
                .on_click(|_, window, _| window.toggle_fullscreen()),
        )
}

/// The bar's empty area: it moves the window and, on Linux, opens the window menu.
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
fn title_path(trail: Div, cx: &App) -> Div {
    h_flex()
        .h_full()
        .min_w_0()
        .flex_shrink_1()
        .mx_2()
        .gap_2()
        .child(
            div()
                .w(px(1.))
                .h(px(17.))
                .bg(cx.theme().border)
                .flex_shrink_0(),
        )
        // Centering the top margin lowers the smaller glyphs by one logical pixel.
        .child(trail.mt(px(2.)))
}

fn brand_mark(brand: impl Into<SharedString>, cx: &App) -> impl IntoElement {
    h_flex()
        .gap(BRAND_GAP)
        .child(
            img(BRAND_MARK.clone())
                .size(BRAND_MARK_SIZE)
                .object_fit(crate::ObjectFit::Contain),
        )
        .child(
            div()
                .text_size(BRAND_TEXT)
                .line_height(BRAND_LINE)
                .font_weight(crate::FontWeight::BOLD)
                .text_color(cx.theme().foreground)
                .child(brand.into()),
        )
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

/// The caption buttons the window shows, or none where the platform draws them.
fn window_controls(window: &Window, cx: &App) -> Option<AnyElement> {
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
    Some(
        h_flex()
            .h_full()
            .flex_shrink_0()
            .children(
                controls
                    .into_iter()
                    .flatten()
                    .map(|control| caption_button(control, cx)),
            )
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
    let tone = crate::rgb(crate::Palette::current(cx).colors().icon_button_foreground);
    div()
        .id(control.id())
        .flex()
        .items_center()
        .justify_center()
        .w(CONTROL_WIDTH)
        .h_full()
        .flex_shrink_0()
        .text_color(tone)
        .hover(move |style| style.bg(hover_bg).text_color(hover_fg))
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
        .child(Icon::new(control.icon()).size(CONTROL_ICON))
        .into_any_element()
}

#[cfg(test)]
#[path = "../../../tests/frontend/ui/src/shell.rs"]
mod tests;
