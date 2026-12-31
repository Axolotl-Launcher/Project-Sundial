// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::{App, Div, Global, Pixels, Styled, Window, h_flex, motion, px, tokens};
use gpui_kit::base::{Transition, transition};
use gpui_kit::prelude::FluentBuilder;

#[derive(Clone, Copy, Default)]
pub struct TitleAccount {
    pub(super) width: Pixels,
    pub(super) requires_label: bool,
}

#[derive(Clone, Copy, Default)]
pub(super) struct AccountSlot {
    pub(super) action: TitleAccount,
    pub(super) visible: bool,
    pub(super) avatar_only: bool,
    pub(super) presence: f32,
    pub(super) reveal: f32,
}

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
        Transition::new(motion::SWAP_DURATION).easing(motion::DECELERATE_MIN),
        window,
        cx,
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NavigationLayout {
    Sidebar,
    CompactSidebar,
    #[default]
    TitleBar,
}

impl Global for NavigationLayout {}

fn page_top_corners(top: f32) -> (Pixels, Pixels) {
    let right = tokens::TOP_NAV_PAGE_RADIUS * top;
    (super::PAGE_RADIUS * (1. - top) + right, right)
}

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
            Self::TitleBar => px(0.),
        }
    }

    pub fn is_top(self) -> bool {
        self == Self::TitleBar
    }

    pub fn page_top_corners(self) -> (Pixels, Pixels) {
        page_top_corners(f32::from(self.is_top()))
    }

    pub fn frame(self, show_labels: bool, window: &mut Window, cx: &mut App) -> NavigationFrame {
        let resize = Transition::new(motion::ENTER_DURATION).easing(motion::DECELERATE_MIN);
        let reveal = Transition::new(motion::SWAP_DURATION).easing(motion::DECELERATE_MID);
        let show_labels = match self {
            Self::Sidebar => true,
            Self::CompactSidebar => false,
            Self::TitleBar => show_labels,
        };
        let top_active = self.is_top();
        let top = transition("menu-top", f32::from(top_active), resize, window, cx);
        let labels = transition("rail-labels", f32::from(show_labels), reveal, window, cx);
        NavigationFrame {
            menu_width: Pixels::ZERO,
            menu_left: Pixels::ZERO,
            account: AccountSlot::default(),
            top_active,
            show_labels,
            top,
            labels,
        }
    }
}

#[derive(Clone, Copy)]
pub struct NavigationFrame {
    pub(super) menu_width: Pixels,
    pub(super) menu_left: Pixels,
    pub(super) account: AccountSlot,
    top_active: bool,
    show_labels: bool,
    pub(super) top: f32,
    pub(super) labels: f32,
}

impl NavigationFrame {
    pub fn top_is_active(self) -> bool {
        self.top_active
    }

    pub fn shows_top_menu(self) -> bool {
        self.top_active || self.top > 0.
    }

    pub(super) fn shows_labels(self) -> bool {
        self.show_labels
    }

    pub(super) fn place_menu(&mut self, left: Pixels, width: Pixels) {
        self.menu_left = left;
        self.menu_width = width;
    }

    pub fn top_progress(self) -> f32 {
        self.top
    }

    pub fn page_top_corners(self) -> (Pixels, Pixels) {
        page_top_corners(self.top)
    }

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
