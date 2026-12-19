// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Home owns the offset for both section snaps and continuous feed scrolling.

use std::time::{Duration, Instant};

use axlauncher_ui::{Context, Pixels, ScrollEvent, Window, point, px};

use super::{Geometry, RootView, Section, sticky};

const SNAP: Duration = Duration::from_millis(320);
const SCROLL: Duration = Duration::from_millis(155);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Wheel {
    Glide(Pixels),
    Scroll(Pixels),
}

/// Cover and news have a snap boundary on either side of the widget grid.
/// When the grid spans multiple viewports, its interior scrolls like the feed.
fn snap_target(
    offset: Pixels,
    delta: Pixels,
    info: Pixels,
    news: Pixels,
    page: Pixels,
) -> Option<Pixels> {
    let down = delta > px(0.);
    if offset < info {
        return Some(if down { info } else { px(0.) });
    }
    let info_end = (news - page).max(info);
    if offset < news {
        if down && offset >= info_end {
            return Some(news);
        }
        if !down && offset > info_end {
            return Some(info_end);
        }
        if !down && offset <= info {
            return Some(px(0.));
        }
        return None;
    }
    if !down && offset == news {
        return Some(info_end);
    }
    None
}

fn ease(progress: f32) -> f32 {
    1. - (1. - progress.clamp(0., 1.)).powi(3)
}

#[derive(Clone, Copy)]
pub(super) struct Glide {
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
    page: Pixels,
    end: Pixels,
}

impl Stops {
    /// Repeat wheel steps accumulate only inside the current free-scrolling region.
    /// A reversal starts at the visible position, not at the previous destination.
    fn destination(self, offset: Pixels, delta: Pixels, glide: Option<Glide>) -> Wheel {
        let continuing = glide.filter(|motion| motion.follows(delta));
        if let Some(motion) = continuing.filter(|motion| motion.snap) {
            return Wheel::Glide(motion.target);
        }
        if let Some(target) = snap_target(offset, delta, self.info, self.news, self.page) {
            return Wheel::Glide(target);
        }
        let pending = continuing.map_or(offset, |motion| motion.target);
        let (min, max) = if offset >= self.news {
            (self.news, self.end)
        } else {
            (self.info, (self.news - self.page).max(self.info))
        };
        Wheel::Scroll((pending + delta).clamp(min, max))
    }
}

impl RootView {
    fn home_offset(&self) -> Pixels {
        -self.home.scroll.offset().y
    }

    fn stops(&self, geometry: Geometry) -> Stops {
        let scroll = &self.home.scroll;
        let top = scroll.bounds_for_item(0).map_or(px(0.), |b| b.top());
        let start = |index, fallback| {
            scroll
                .bounds_for_item(index)
                .map_or(fallback, |b| b.top() - top)
        };
        let info = start(1, geometry.page);
        let end = scroll.max_offset().y.max(info);
        let news = start(2, info + geometry.page).clamp(info, end);
        Stops {
            info,
            news,
            page: geometry.page,
            end,
        }
    }

    pub(super) fn home_progress(&self, geometry: Geometry) -> f32 {
        (self.home_offset() / (geometry.page - sticky::HEIGHT)).clamp(0., 1.)
    }

    pub(super) fn home_section(&self, geometry: Geometry) -> Section {
        let stops = self.stops(geometry);
        let middle = self.home_offset() + geometry.page / 2.;
        if middle < stops.info {
            Section::Instance
        } else if middle < stops.news {
            Section::Info
        } else {
            Section::News
        }
    }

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
        let stops = self.stops(geometry);
        let offset = self.home_offset();
        let step = stops.destination(offset, delta, self.home.glide);
        let (target, snap) = match step {
            Wheel::Glide(target) => (target, true),
            Wheel::Scroll(target) => (target, false),
        };
        if delta > px(0.) && target >= stops.news && stops.end - target <= geometry.page * 1.1 {
            self.load_news(cx);
        }
        self.home_glide(target, snap, cx);
    }

    pub(super) fn home_glide_to(
        &mut self,
        section: Section,
        geometry: Geometry,
        cx: &mut Context<'_, Self>,
    ) {
        let stops = self.stops(geometry);
        if section == Section::News && self.home.news.initial() {
            self.load_news(cx);
        }
        let target = match section {
            Section::Instance => px(0.),
            Section::Info => stops.info,
            Section::News => stops.news,
        };
        self.home_glide(target, true, cx);
    }

    pub(in crate::panel) fn home_reset(&mut self) {
        self.home.glide = None;
        self.home.scroll.set_offset(point(px(0.), px(0.)));
    }

    fn home_glide(&mut self, target: Pixels, snap: bool, cx: &mut Context<'_, Self>) {
        self.accounts.update(cx, |panel, cx| panel.dismiss_menu(cx));
        if self
            .home
            .glide
            .is_some_and(|motion| motion.target == target)
        {
            return;
        }
        let start = self.home_offset();
        let duration = if snap { SNAP } else { SCROLL };
        if cx.reduce_motion() || (target - start).abs() < px(1.) {
            self.home.glide = None;
            self.home.scroll.set_offset(point(px(0.), -target));
        } else {
            self.home.glide = Some(Glide {
                start,
                target,
                snap,
                began: cx.background_executor().now(),
                duration,
            });
        }
        cx.notify();
    }

    /// Sample before drawing the header and the content so they never differ by a frame.
    pub(super) fn advance_home_scroll(&mut self, window: &Window, cx: &Context<'_, Self>) {
        let Some(motion) = self.home.glide else {
            return;
        };
        let offset = motion.at(cx.background_executor().now());
        if offset == motion.target || cx.reduce_motion() {
            self.home.glide = None;
            self.home.scroll.set_offset(point(px(0.), -motion.target));
        } else {
            self.home.scroll.set_offset(point(px(0.), -offset));
            window.request_animation_frame();
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/home/scroll.rs"]
mod tests;
