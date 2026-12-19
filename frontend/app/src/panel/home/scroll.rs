// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Section snapping: the wheel glides between section starts until the news scrolls freely.

use std::time::{Duration, Instant};

use axlauncher_ui::{
    AsyncApp, BackgroundExecutor, Context, Pixels, ScrollEvent, WeakEntity, Window, point, px,
};

use super::{Geometry, RootView, Section, sticky};

const GLIDE: Duration = Duration::from_millis(320);
const FRAME: Duration = Duration::from_millis(16);
/// A wheel step smaller than this is treated as noise.
const WHEEL_DEADZONE: Pixels = px(1.);

/// Where a wheel step should take the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Wheel {
    /// Glide to this scroll offset.
    Glide(Pixels),
    /// Leave the step to ordinary scrolling.
    Free,
}

/// Decides a wheel step from the current offset and the two later section starts.
///
/// `info` and `news` are the offsets where those sections begin and `page` is
/// the visible height. A positive `delta` scrolls toward the news.
pub(super) fn wheel_target(
    offset: Pixels,
    delta: Pixels,
    info: Pixels,
    news: Pixels,
    page: Pixels,
) -> Wheel {
    let down = delta > px(0.);
    if offset < info {
        return Wheel::Glide(if down { info } else { px(0.) });
    }
    // A taller information section scrolls freely between its own edges.
    let info_end = (news - page).max(info);
    if offset < news {
        if down && offset >= info_end {
            return Wheel::Glide(news);
        }
        if !down && offset > info && offset + delta < info {
            return Wheel::Glide(info);
        }
        if !down && offset <= info {
            return Wheel::Glide(px(0.));
        }
        return Wheel::Free;
    }
    if !down && offset > news && offset + delta < news {
        return Wheel::Glide(news);
    }
    if !down && offset <= news {
        return Wheel::Glide(info_end);
    }
    Wheel::Free
}

/// Eases a glide from 0 to 1 with a soft landing.
pub(super) fn ease(progress: f32) -> f32 {
    1. - (1. - progress.clamp(0., 1.)).powi(3)
}

impl RootView {
    fn home_offset(&self) -> Pixels {
        -self.home.scroll.offset().y
    }

    /// The offsets at which the information and news sections begin.
    fn home_starts(&self, geometry: Geometry) -> (Pixels, Pixels) {
        let info = geometry.page;
        let news = self
            .home
            .scroll
            .bounds_for_item(0)
            .zip(self.home.scroll.bounds_for_item(2))
            .map_or(info + geometry.page, |(first, third)| {
                third.top() - first.top()
            });
        (info, news.max(info))
    }

    /// How far the first section has given way to the pinned bar, from 0 to 1.
    pub(super) fn home_progress(&self, geometry: Geometry) -> f32 {
        let distance = geometry.page - sticky::HEIGHT;
        (self.home_offset() / distance).clamp(0., 1.)
    }

    pub(super) fn home_section(&self, geometry: Geometry) -> Section {
        let (info, news) = self.home_starts(geometry);
        let middle = self.home_offset() + geometry.page / 2.;
        if middle < info {
            Section::Instance
        } else if middle < news {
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
        self.accounts.update(cx, |panel, cx| panel.dismiss_menu(cx));
        let delta = -event.delta.pixel_delta(window.line_height()).y;
        if delta.abs() < WHEEL_DEADZONE {
            return;
        }
        let (info, news) = self.home_starts(geometry);
        if delta > px(0.)
            && self.home_offset() + geometry.page * 2. >= news
            && self.home.scroll.max_offset().y - self.home_offset() <= geometry.page * 1.1
        {
            self.load_news(cx);
        }
        let Wheel::Glide(target) =
            wheel_target(self.home_offset(), delta, info, news, geometry.page)
        else {
            self.home.glide = None;
            cx.notify();
            return;
        };
        if target == news && self.home.news.initial() {
            self.load_news(cx);
        }
        cx.stop_propagation();
        if self.home.glide.is_none() {
            self.home_glide(target, cx);
        }
    }

    pub(super) fn home_glide_to(
        &mut self,
        section: Section,
        geometry: Geometry,
        cx: &mut Context<'_, Self>,
    ) {
        let (info, news) = self.home_starts(geometry);
        if section == Section::News && self.home.news.initial() {
            self.load_news(cx);
        }
        let target = match section {
            Section::Instance => px(0.),
            Section::Info => info,
            Section::News => news,
        };
        self.home_glide(target, cx);
    }

    /// Opening Home again starts at the first section, with no transition.
    pub(in crate::panel) fn home_reset(&mut self) {
        self.home.glide = None;
        self.home.scroll.set_offset(point(px(0.), px(0.)));
    }

    fn home_glide(&mut self, target: Pixels, cx: &mut Context<'_, Self>) {
        self.accounts.update(cx, |panel, cx| panel.dismiss_menu(cx));
        let start = self.home_offset();
        if cx.reduce_motion() || (target - start).abs() < px(1.) {
            self.home_place(target, cx);
            self.home.glide = None;
            return;
        }
        let timer = cx.background_executor().clone();
        self.home.glide =
            Some(cx.spawn(async move |view, cx| glide(view, cx, timer, start, target).await));
    }

    fn home_place(&mut self, offset: Pixels, cx: &mut Context<'_, Self>) {
        self.home.scroll.set_offset(point(px(0.), -offset));
        cx.notify();
    }
}

/// Moves the page from `start` to `target` one frame at a time.
async fn glide(
    view: WeakEntity<RootView>,
    cx: &mut AsyncApp,
    timer: BackgroundExecutor,
    start: Pixels,
    target: Pixels,
) {
    let began = Instant::now();
    let mut progress = 0.;
    while progress < 1. {
        timer.timer(FRAME).await;
        progress = began.elapsed().as_secs_f32() / GLIDE.as_secs_f32();
        let offset = start + (target - start) * ease(progress);
        let step = view.update(cx, |view, cx| view.home_place(offset, cx));
        progress = step.map_or(1., |()| progress);
    }
    view.update(cx, |view, _| view.home.glide = None)
        .unwrap_or_else(|error| tracing::debug!(%error, "Home closed"));
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/home/scroll.rs"]
mod tests;
