// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::motion_tokens::{SLIDE_IN, UNDERLINE_DURATION, UNDERLINE_STRETCH};
use crate::{ActiveTheme, App, Div, Hsla, InteractiveElement, Pixels, Styled, Window, div, tokens};
use gpui_kit::base::{Easing, Interpolate, Transition, transition};

const STRETCH_END: f32 = 1. / 3.;

#[derive(Clone, Copy, PartialEq)]
struct Anchor {
    index: f32,
    footer: f32,
}

impl Anchor {
    fn blend(self, target: Self, t: f32) -> Self {
        Self {
            index: self.index.interpolate(&target.index, t),
            footer: self.footer.interpolate(&target.footer, t),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct SelectionSpan {
    first: Anchor,
    last: Anchor,
}

impl SelectionSpan {
    pub(super) fn top(index: usize, window: &mut Window, cx: &mut App) -> Self {
        Self::follow("top-navigation-span", index, false, window, cx)
    }

    fn follow(
        id: &'static str,
        index: usize,
        in_footer: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let anchor = Anchor {
            index: index as f32,
            footer: f32::from(in_footer),
        };
        transition(
            id,
            Self {
                first: anchor,
                last: anchor,
            },
            Transition::new(UNDERLINE_DURATION).easing(Easing::Linear),
            window,
            cx,
        )
    }

    pub(super) fn weights(self, index: usize) -> (f32, f32) {
        let weight = |tab: Anchor| (1. - (tab.index - index as f32).abs()).max(0.);
        (weight(self.first), weight(self.last))
    }

    fn blend(self, target: Self, t: f32) -> Self {
        Self {
            first: self.first.blend(target.first, t),
            last: self.last.blend(target.last, t),
        }
    }
}

impl Interpolate for SelectionSpan {
    fn interpolate(&self, target: &Self, progress: f32) -> Self {
        let mut extended = *self;
        if target.first.index < self.first.index {
            extended.first = target.first;
        } else if target.last.index > self.last.index {
            extended.last = target.last;
        }
        let start = if extended == *self { 0. } else { STRETCH_END };
        if progress < start {
            return self.blend(extended, UNDERLINE_STRETCH.sample(progress / STRETCH_END));
        }
        extended.blend(*target, SLIDE_IN.sample((progress - start) / (1. - start)))
    }
}

#[derive(Clone, Copy)]
pub(super) struct RailSelection {
    top: Pixels,
    height: Pixels,
    color: Hsla,
}

impl RailSelection {
    pub(super) fn marker(color: Hsla) -> Div {
        div()
            .debug_selector(|| "sidebar-selection".into())
            .absolute()
            .left_0()
            .w(tokens::NAV_UNDERLINE)
            .h(tokens::NAV_ICON_SIZE)
            .rounded_full()
            .bg(color)
    }

    pub(super) fn render(self) -> Div {
        Self::marker(self.color).top(self.top).h(self.height)
    }

    pub(super) fn follow(
        tile_height: Pixels,
        index: usize,
        primary: usize,
        footer: usize,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Self> {
        let span = SelectionSpan::follow(
            "sidebar-selection-span",
            index,
            index >= primary,
            window,
            cx,
        );
        if span.first == span.last && span.first.index == index as f32 {
            return None;
        }
        let gap = tokens::SIDEBAR_GROUP_GAP;
        let step = tile_height + gap;
        let available = super::window_content_size(window).height
            - super::TITLE_BAR_HEIGHT
            - tokens::SIDEBAR_TOP
            - tokens::SIDEBAR_BOTTOM;
        let groups = step * (primary + footer) as f32 - gap * 2.;
        let extra = (available - groups).max(tokens::SIDEBAR_SPACER_MIN) - gap;
        let position = |anchor: Anchor| step * anchor.index + extra * anchor.footer;
        let first = position(span.first);
        Some(Self {
            top: first + (tile_height - tokens::NAV_ICON_SIZE) / 2.,
            height: position(span.last) - first + tokens::NAV_ICON_SIZE,
            color: cx.theme().ring,
        })
    }
}
