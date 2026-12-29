// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Chrome shared by the shell and pages that measure their own viewport.

use super::TITLE_BAR_HEIGHT;
use crate::{App, Div, Global, Pixels, Styled, Window, h_flex, motion, px, tokens};
use gpui_kit::base::{Transition, transition};
use gpui_kit::prelude::FluentBuilder;

/// Measured title action and its priority when horizontal space runs short.
#[derive(Clone, Copy, Default)]
pub struct TitleAccount {
    pub(super) width: Pixels,
    pub(super) priority: bool,
}

#[derive(Clone, Copy, Default)]
pub(super) struct AccountSlot {
    pub(super) action: TitleAccount,
    pub(super) visible: bool,
    pub(super) presence: f32,
    pub(super) reveal: f32,
}

/// Keep text inside its animated slot and release the mask once it is fully open.
pub(super) fn revealing_row(progress: f32) -> Div {
    h_flex()
        .min_w_0()
        .opacity(progress)
        .when(progress < 1., |row| row.overflow_hidden())
}

pub(super) fn title_reveal(
    id: &'static str,
    visible: bool,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    transition(
        id,
        f32::from(visible),
        Transition::new(motion::SWAP_DURATION).easing(tokens::DECELERATE_MIN),
        window,
        cx,
    )
}

/// Where the shell reserves space around page content.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NavigationLayout {
    Sidebar,
    CompactSidebar,
    #[default]
    TitleBar,
    SeparateRow,
}

impl Global for NavigationLayout {}

impl NavigationLayout {
    pub fn current(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }

    pub fn apply(self, cx: &mut App) {
        if self != Self::current(cx) {
            cx.set_global(self);
            cx.refresh_windows();
        }
    }

    pub fn sidebar_width(self) -> Pixels {
        match self {
            Self::Sidebar => tokens::SIDEBAR_WIDTH,
            Self::CompactSidebar => tokens::NAV_COMPACT_SIDE + tokens::SIDEBAR_INSET_X * 2.,
            Self::TitleBar | Self::SeparateRow => px(0.),
        }
    }

    pub fn row_height(self, window: &Window) -> Pixels {
        if self != Self::SeparateRow {
            return px(0.);
        }
        (window.viewport_size().height - TITLE_BAR_HEIGHT - tokens::PAGE_MIN_HEIGHT)
            .clamp(tokens::CONTROL_HEIGHT, tokens::NAV_ROW_HEIGHT)
    }

    pub fn page_height(self, window: &Window) -> Pixels {
        (window.viewport_size().height - TITLE_BAR_HEIGHT - self.row_height(window))
            .max(tokens::PAGE_MIN_HEIGHT)
    }

    pub fn is_top(self) -> bool {
        matches!(self, Self::TitleBar | Self::SeparateRow)
    }

    /// Only a page meeting the sidebar has an inset upper-left corner.
    pub fn page_corner(self) -> Pixels {
        if self.is_top() {
            Pixels::ZERO
        } else {
            super::PAGE_RADIUS
        }
    }

    pub fn frame(self, window: &mut Window, cx: &mut App) -> NavigationFrame {
        let resize = Transition::new(motion::ENTER_DURATION).easing(tokens::DECELERATE_MIN);
        let reveal = Transition::new(motion::SWAP_DURATION).easing(motion::DECELERATE_MID);
        let compact = self == Self::CompactSidebar;
        let top = transition(
            "menu-top",
            f32::from(self.is_top()),
            resize.clone(),
            window,
            cx,
        );
        let separate = transition(
            "menu-row",
            f32::from(self == Self::SeparateRow),
            resize,
            window,
            cx,
        );
        let labels = transition("rail-labels", f32::from(!compact), reveal, window, cx);
        NavigationFrame {
            menu_width: Pixels::ZERO,
            menu_left: Pixels::ZERO,
            account: AccountSlot::default(),
            compact,
            top,
            separate,
            labels,
            row_height: Self::SeparateRow.row_height(window) * separate,
        }
    }
}

/// Share one reversible sample between the menu and the space reserved for it.
#[derive(Clone, Copy)]
pub struct NavigationFrame {
    pub(super) menu_width: Pixels,
    pub(super) menu_left: Pixels,
    pub(super) account: AccountSlot,
    pub(super) compact: bool,
    pub(super) top: f32,
    pub(super) separate: f32,
    pub(super) labels: f32,
    pub(super) row_height: Pixels,
}

impl NavigationFrame {
    pub(super) fn tile_width(self) -> Pixels {
        tokens::NAV_COMPACT_SIDE + (tokens::NAV_WIDTH - tokens::NAV_COMPACT_SIDE) * self.labels
    }

    pub(super) fn tile_height(self) -> Pixels {
        tokens::NAV_COMPACT_SIDE + (tokens::NAV_HEIGHT - tokens::NAV_COMPACT_SIDE) * self.labels
    }

    pub fn sidebar_width(self) -> Pixels {
        (self.tile_width() + tokens::SIDEBAR_INSET_X * 2.) * (1. - self.top)
    }
}
