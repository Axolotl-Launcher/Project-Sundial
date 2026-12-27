// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Page viewports smooth line-wheel input and apply precise gestures directly.

use std::time::{Duration, Instant};

use crate::prelude::*;
use crate::{
    App, Div, ElementId, Entity, IntoElement, Pixels, RenderOnce, ScrollDelta, ScrollEvent,
    ScrollHandle, ScrollableElement, Window, motion::DECELERATE_MID, v_flex,
};
use gpui_kit::base::ScrollBounce;

const WHEEL_DURATION: Duration = Duration::from_millis(150);

#[derive(IntoElement)]
pub struct PageScroll {
    id: ElementId,
    content: Div,
    handle: Option<ScrollHandle>,
    scrollbar: bool,
    horizontal: bool,
}

/// Fill the space below a fixed header and keep the scrollbar at the viewport edge.
pub fn page_scroll(id: impl Into<ElementId>, content: Div) -> PageScroll {
    PageScroll {
        id: id.into(),
        content,
        handle: None,
        scrollbar: true,
        horizontal: false,
    }
}

impl PageScroll {
    pub fn horizontal(mut self) -> Self {
        self.horizontal = true;
        self
    }

    pub fn track_scroll(mut self, handle: &ScrollHandle) -> Self {
        self.handle = Some(handle.clone());
        self
    }

    pub fn without_scrollbar(mut self) -> Self {
        self.scrollbar = false;
        self
    }
}

struct Glide {
    horizontal: bool,
    start: Pixels,
    last: Pixels,
    target: Pixels,
    started: Instant,
}

impl Glide {
    fn wheel(
        motion: &Entity<Option<Self>>,
        handle: &ScrollHandle,
        horizontal: bool,
        event: &ScrollEvent,
        window: &Window,
        cx: &mut App,
    ) {
        let max = if horizontal {
            handle.max_offset().x
        } else {
            handle.max_offset().y
        };
        if max <= Pixels::ZERO {
            return;
        }
        let pixels = event.delta.pixel_delta(window.line_height());
        let vertical = pixels.y.abs() >= pixels.x.abs();
        if !horizontal && !vertical {
            return;
        }
        let delta = if vertical { pixels.y } else { pixels.x };
        let mut offset = handle.offset();
        let position = if horizontal {
            &mut offset.x
        } else {
            &mut offset.y
        };
        let start = *position;
        let next = (start + delta).clamp(-max, Pixels::ZERO);
        if next == start {
            motion.update(cx, |glide, _| *glide = None);
            return;
        }
        cx.stop_propagation();
        if cx.reduce_motion() || !matches!(event.delta, ScrollDelta::Lines(_)) {
            *position = next;
            handle.set_offset(offset);
            window.request_animation_frame();
            motion.update(cx, |glide, _| *glide = None);
            return;
        }
        motion.update(cx, |glide, cx| {
            // Accumulate consecutive ticks, but reverse from the visible position.
            let base = glide
                .as_ref()
                .filter(|g| g.last == start && (g.target > start) == (delta > Pixels::ZERO))
                .map_or(start, |g| g.target);
            let target = (base + delta).clamp(-max, Pixels::ZERO);
            *glide = (target != start).then(|| Self {
                horizontal,
                start,
                last: start,
                target,
                started: cx.background_executor().now(),
            });
            cx.notify();
        });
    }

    fn advance(mut self, handle: &ScrollHandle, window: &Window, cx: &App) -> Option<Self> {
        let mut offset = handle.offset();
        // A scrollbar drag, page reset or layout clamp supersedes the wheel.
        let (position, max) = if self.horizontal {
            (&mut offset.x, handle.max_offset().x)
        } else {
            (&mut offset.y, handle.max_offset().y)
        };
        if *position != self.last {
            return None;
        }
        let elapsed = cx
            .background_executor()
            .now()
            .saturating_duration_since(self.started);
        self.target = self.target.clamp(-max, Pixels::ZERO);
        self.last = if cx.reduce_motion() || elapsed >= WHEEL_DURATION {
            self.target
        } else {
            let progress = elapsed.as_secs_f32() / WHEEL_DURATION.as_secs_f32();
            self.start + (self.target - self.start) * DECELERATE_MID.sample(progress)
        };
        *position = self.last;
        handle.set_offset(offset);
        if self.last == self.target {
            return None;
        }
        window.request_animation_frame();
        Some(self)
    }
}

impl RenderOnce for PageScroll {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id;
        let handle = self.handle.unwrap_or_else(|| {
            window
                .use_keyed_state((id.clone(), "offset"), cx, |_, _| ScrollHandle::new())
                .read(cx)
                .clone()
        });
        let motion = window.use_keyed_state((id.clone(), "wheel"), cx, |_, _| None::<Glide>);
        motion.update(cx, |glide, cx| {
            *glide = glide
                .take()
                .and_then(|active| active.advance(&handle, window, cx));
        });
        let scroll = handle.clone();
        let horizontal = self.horizontal;
        let content = self
            .content
            .flex_none()
            .when(horizontal, |v| v.h_full().min_w_full())
            .when(!horizontal, |v| v.min_h_full().w_full())
            .on_scroll(move |event, window, cx| {
                Glide::wheel(&motion, &scroll, horizontal, event, window, cx)
            });
        let area = v_flex()
            .id((id.clone(), "area"))
            .size_full()
            .when(horizontal, |v| v.flex_row().overflow_x_scroll())
            .when(!horizontal, |v| v.overflow_y_scroll())
            .restrict_scroll_to_axis()
            .track_scroll(&handle)
            .child(content);
        v_flex()
            .id(id.clone())
            .relative()
            .size_full()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(ScrollBounce::new((id, "bounce"), &handle, area).scroll_wheel(false))
            .when(self.scrollbar && !horizontal, |view| {
                view.vertical_scrollbar(&handle)
            })
            .when(self.scrollbar && horizontal, |view| {
                view.horizontal_scrollbar(&handle)
            })
    }
}

#[cfg(all(test, feature = "test-support"))]
#[path = "../../../../tests/frontend/ui/src/shell/page_scroll.rs"]
mod tests;
