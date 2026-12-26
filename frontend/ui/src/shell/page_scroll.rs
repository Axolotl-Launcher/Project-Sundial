// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Page viewports smooth line-wheel input while precise gestures stay with GPUI.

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
    wheel_duration: Duration,
}

/// Fill the space below a fixed header and keep the scrollbar at the viewport edge.
pub fn page_scroll(id: impl Into<ElementId>, content: Div) -> PageScroll {
    PageScroll {
        id: id.into(),
        content,
        handle: None,
        scrollbar: true,
        wheel_duration: WHEEL_DURATION,
    }
}

impl PageScroll {
    pub fn track_scroll(mut self, handle: &ScrollHandle) -> Self {
        self.handle = Some(handle.clone());
        self
    }

    pub fn wheel_duration(mut self, duration: Duration) -> Self {
        self.wheel_duration = duration;
        self
    }

    pub fn without_scrollbar(mut self) -> Self {
        self.scrollbar = false;
        self
    }
}

struct Glide {
    start: Pixels,
    last: Pixels,
    target: Pixels,
    started: Instant,
}

impl Glide {
    fn wheel(
        motion: &Entity<Option<Self>>,
        handle: &ScrollHandle,
        event: &ScrollEvent,
        window: &Window,
        cx: &mut App,
    ) {
        let ScrollDelta::Lines(lines) = event.delta else {
            motion.update(cx, |glide, _| *glide = None);
            return;
        };
        if cx.reduce_motion() || lines.y == 0. || lines.x.abs() > lines.y.abs() {
            return;
        }
        let start = handle.offset().y;
        let delta = event.delta.pixel_delta(window.line_height()).y;
        motion.update(cx, |glide, cx| {
            // Accumulate consecutive ticks, but reverse from the visible position.
            let base = glide
                .as_ref()
                .filter(|g| g.last == start && (g.target > start) == (delta > Pixels::ZERO))
                .map_or(start, |g| g.target);
            let target = (base + delta).clamp(-handle.max_offset().y, Pixels::ZERO);
            *glide = (target != start).then(|| Self {
                start,
                last: start,
                target,
                started: cx.background_executor().now(),
            });
            cx.notify();
        });
        cx.stop_propagation();
    }

    fn advance(
        mut self,
        handle: &ScrollHandle,
        duration: Duration,
        window: &Window,
        cx: &App,
    ) -> Option<Self> {
        let mut offset = handle.offset();
        // A scrollbar drag, page reset or layout clamp supersedes the wheel.
        if offset.y != self.last {
            return None;
        }
        let elapsed = cx
            .background_executor()
            .now()
            .saturating_duration_since(self.started);
        self.target = self.target.clamp(-handle.max_offset().y, Pixels::ZERO);
        self.last = if cx.reduce_motion() || elapsed >= duration {
            self.target
        } else {
            let progress = elapsed.as_secs_f32() / duration.as_secs_f32();
            self.start + (self.target - self.start) * DECELERATE_MID.sample(progress)
        };
        offset.y = self.last;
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
                .and_then(|active| active.advance(&handle, self.wheel_duration, window, cx));
        });
        let scroll = handle.clone();
        let content = self
            .content
            .flex_none()
            .min_h_full()
            .w_full()
            .on_scroll(move |event, window, cx| Glide::wheel(&motion, &scroll, event, window, cx));
        let area = v_flex()
            .id((id.clone(), "area"))
            .size_full()
            .overflow_y_scroll()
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
            .when(self.scrollbar, |view| view.vertical_scrollbar(&handle))
    }
}

#[cfg(all(test, feature = "test-support"))]
#[path = "../../../../tests/frontend/ui/src/shell/page_scroll.rs"]
mod tests;
