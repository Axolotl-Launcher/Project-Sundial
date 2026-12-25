// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Only the cover snaps. Widgets and news share one continuous scroll range.

use std::time::{Duration, Instant};

use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    App, Context, Div, Pixels, ScrollEvent, ScrollHandle, Stateful, Window, point, px, v_flex,
};

use super::{Geometry, RootView, Section, sticky};

const SNAP: Duration = Duration::from_millis(320);
const SCROLL: Duration = Duration::from_millis(155);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Wheel {
    Glide(Pixels),
    Scroll(Pixels),
}

fn ease(progress: f32) -> f32 {
    1. - (1. - progress.clamp(0., 1.)).powi(3)
}

#[derive(Clone, Copy)]
struct Glide {
    start: Pixels,
    target: Pixels,
    began: Instant,
    duration: Duration,
    snap: bool,
}

impl Glide {
    fn at(self, now: Instant) -> Pixels {
        let t =
            now.saturating_duration_since(self.began).as_secs_f32() / self.duration.as_secs_f32();
        if t >= 1. {
            return self.target;
        }
        self.start + (self.target - self.start) * ease(t)
    }

    fn follows(self, delta: Pixels) -> bool {
        (self.target > self.start) == (delta > px(0.))
    }
}

#[derive(Clone, Copy)]
struct Stops {
    info: Pixels,
    news: Pixels,
    end: Pixels,
}

impl Stops {
    /// Repeat wheel steps accumulate across the widget and news sections.
    /// A reversal starts at the visible position, not at the previous destination.
    fn destination(self, offset: Pixels, delta: Pixels, glide: Option<Glide>) -> Wheel {
        let continuing = glide.filter(|motion| motion.follows(delta));
        if let Some(motion) = continuing.filter(|motion| motion.snap) {
            return Wheel::Glide(motion.target);
        }
        if offset <= self.info && delta < px(0.) {
            return Wheel::Glide(px(0.));
        }
        if offset < self.info {
            return Wheel::Glide(self.info);
        }
        let pending = continuing.map_or(offset, |motion| motion.target);
        Wheel::Scroll((pending + delta).clamp(self.info, self.end))
    }
}

#[derive(Default)]
pub(super) struct Scroll {
    handle: ScrollHandle,
    glide: Option<Glide>,
}

pub(super) struct Frame {
    pub(super) geometry: Geometry,
    pub(super) progress: f32,
    pub(super) current: Section,
    pub(super) sections: Stateful<Div>,
}

impl Scroll {
    pub(super) fn frame(&mut self, window: &Window, cx: &App) -> Frame {
        let geometry = Geometry::new(window);
        self.advance(window, cx);
        Frame {
            geometry,
            progress: self.progress(geometry),
            current: self.section(geometry),
            sections: self.sections(),
        }
    }

    fn sections(&self) -> Stateful<Div> {
        v_flex()
            .id("home-scroll")
            .size_full()
            // GPUI must not apply the wheel delta before the section controller.
            .overflow_hidden()
            .track_scroll(&self.handle)
    }

    pub(super) fn offset(&self) -> Pixels {
        -self.handle.offset().y
    }

    fn stops(&self, geometry: Geometry) -> Stops {
        let scroll = &self.handle;
        let top = scroll.bounds_for_item(0).map_or(px(0.), |b| b.top());
        let start = |index, fallback| {
            scroll
                .bounds_for_item(index)
                .map_or(fallback, |b| b.top() - top)
        };
        let info = start(1, geometry.page);
        let end = scroll.max_offset().y.max(info);
        let news = start(2, info + geometry.page).clamp(info, end);
        Stops { info, news, end }
    }

    fn progress(&self, geometry: Geometry) -> f32 {
        (self.offset() / (geometry.page - sticky::HEIGHT)).clamp(0., 1.)
    }

    pub(super) fn section(&self, geometry: Geometry) -> Section {
        let stops = self.stops(geometry);
        let middle = self.offset() + geometry.page / 2.;
        if middle < stops.info {
            Section::Instance
        } else if middle < stops.news {
            Section::Info
        } else {
            Section::News
        }
    }

    pub(super) fn news_visible(&self, geometry: Geometry) -> bool {
        self.offset() + geometry.page > self.stops(geometry).news
    }

    fn wheel(&self, delta: Pixels, geometry: Geometry, initial: bool) -> (Wheel, bool) {
        let stops = self.stops(geometry);
        let movement = stops.destination(self.offset(), delta, self.glide);
        let (Wheel::Glide(target) | Wheel::Scroll(target)) = movement;
        let near_news = if initial {
            target + geometry.page > stops.news
        } else {
            stops.end - target <= geometry.page * 1.1
        };
        (movement, delta > px(0.) && near_news)
    }

    fn target(&self, section: Section, geometry: Geometry) -> Pixels {
        let stops = self.stops(geometry);
        match section {
            Section::Instance => px(0.),
            Section::Info => stops.info,
            Section::News => stops.news,
        }
    }

    pub(super) fn reset(&mut self) {
        self.glide = None;
        self.handle.set_offset(point(px(0.), px(0.)));
    }

    fn glide(&mut self, movement: Wheel, cx: &App) -> bool {
        let (target, snap) = match movement {
            Wheel::Glide(target) => (target, true),
            Wheel::Scroll(target) => (target, false),
        };
        if self.glide.is_some_and(|motion| motion.target == target) {
            return false;
        }
        let start = self.offset();
        let duration = if snap { SNAP } else { SCROLL };
        if cx.reduce_motion() || (target - start).abs() < px(1.) {
            self.glide = None;
            self.handle.set_offset(point(px(0.), -target));
        } else {
            self.glide = Some(Glide {
                start,
                target,
                snap,
                began: cx.background_executor().now(),
                duration,
            });
        }
        true
    }

    /// Sample before drawing the header and the content so they never differ by a frame.
    fn advance(&mut self, window: &Window, cx: &App) {
        let Some(motion) = self.glide else {
            return;
        };
        let offset = motion.at(cx.background_executor().now());
        if offset == motion.target || cx.reduce_motion() {
            self.glide = None;
            self.handle.set_offset(point(px(0.), -motion.target));
        } else {
            self.handle.set_offset(point(px(0.), -offset));
            window.request_animation_frame();
        }
    }
}

impl RootView {
    pub(super) fn home_wheel(
        &mut self,
        event: &ScrollEvent,
        geometry: Geometry,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let delta = -event.delta.pixel_delta(window.line_height()).y;
        if delta == px(0.) {
            return;
        }
        cx.stop_propagation();
        let (movement, load_news) =
            self.home
                .scroll
                .wheel(delta, geometry, self.home.news.initial());
        if load_news {
            self.load_news(cx);
        }
        self.home_glide(movement, cx);
    }

    pub(super) fn home_glide_to(
        &mut self,
        section: Section,
        geometry: Geometry,
        cx: &mut Context<'_, Self>,
    ) {
        if section == Section::News && self.home.news.initial() {
            self.load_news(cx);
        }
        let target = self.home.scroll.target(section, geometry);
        self.home_glide(Wheel::Glide(target), cx);
    }

    fn home_glide(&mut self, movement: Wheel, cx: &mut Context<'_, Self>) {
        self.accounts.update(cx, |panel, cx| panel.dismiss_menu(cx));
        if self.home.scroll.glide(movement, cx) {
            cx.notify();
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/home/scroll.rs"]
mod tests;
