// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Animate discrete map commands in wall time. Gestures always start from the displayed view.

use std::time::{Duration, Instant};

use super::{
    Camera, SeedMap,
    camera::{MAX_SCALE, MIN_SCALE},
};
use axlauncher_ui::{
    Context, Pixels, Point, Window,
    motion::{DECELERATE_MID, SWAP_DURATION},
};

/// Duration of a mouse wheel zoom transition on the seed map.
const WHEEL_DURATION: Duration = Duration::from_millis(150);

#[derive(Clone, Copy)]
enum Movement {
    Zoom {
        anchor: Point<Pixels>,
        from: f64,
        to: f64,
    },
    Pan {
        from: [f64; 2],
        to: [f64; 2],
    },
}

#[derive(Clone, Copy)]
pub(super) struct Motion {
    started: Instant,
    movement: Movement,
}

impl Movement {
    fn duration(self) -> Duration {
        match self {
            Self::Zoom { .. } => WHEEL_DURATION,
            Self::Pan { .. } => SWAP_DURATION,
        }
    }

    fn apply(self, camera: &mut Camera, progress: f64) {
        match self {
            Self::Zoom { anchor, from, to } => {
                camera.zoom_to(anchor, zoom_scale(from, to, progress))
            }
            Self::Pan { from, to } => camera.move_to(pan_center(from, to, progress)),
        }
    }
}

fn zoom_scale(from: f64, to: f64, progress: f64) -> f64 {
    if progress >= 1. {
        to
    } else {
        from * (to / from).powf(progress)
    }
}

fn pan_center(from: [f64; 2], to: [f64; 2], progress: f64) -> [f64; 2] {
    if progress >= 1. {
        to
    } else {
        std::array::from_fn(|i| from[i] + (to[i] - from[i]) * progress)
    }
}

impl Motion {
    fn advance(self, camera: &mut Camera, now: Instant, reduced: bool) -> bool {
        let elapsed = now.saturating_duration_since(self.started);
        let duration = self.movement.duration();
        if reduced || elapsed >= duration {
            self.movement.apply(camera, 1.);
            return true;
        }
        let progress = elapsed.as_secs_f32() / duration.as_secs_f32();
        self.movement
            .apply(camera, f64::from(DECELERATE_MID.sample(progress)));
        false
    }
}

impl SeedMap {
    pub(super) fn animate_camera(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(motion) = self.motion else { return };
        if motion.advance(
            &mut self.camera,
            cx.background_executor().now(),
            cx.reduce_motion(),
        ) {
            self.motion = None;
            self.sync_center(window, cx);
            self.refresh(cx);
        } else {
            window.request_animation_frame();
        }
    }

    pub(super) fn stop_camera(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.motion.take().is_some() {
            self.sync_center(window, cx);
            self.refresh(cx);
        }
    }

    fn navigate(
        &mut self,
        movement: Movement,
        animate: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !animate || cx.reduce_motion() {
            self.motion = None;
            movement.apply(&mut self.camera, 1.);
            self.sync_center(window, cx);
            self.refresh(cx);
            return;
        }
        self.motion = Some(Motion {
            started: cx.background_executor().now(),
            movement,
        });
        cx.notify();
    }

    pub(super) fn zoom(
        &mut self,
        anchor: Point<Pixels>,
        factor: f64,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.drag.is_some() || factor == 1. {
            return;
        }
        let from = self.camera.scale;
        // Consecutive notches accumulate. A reversal brakes from what is visible.
        let base = match self.motion.map(|motion| motion.movement) {
            Some(Movement::Zoom { to, .. }) if (to < from) == (factor > 1.) => to,
            _ => from,
        };
        let to = (base / factor).clamp(MIN_SCALE, MAX_SCALE);
        self.navigate(Movement::Zoom { anchor, from, to }, from != to, window, cx);
    }

    pub(super) fn center_on(
        &mut self,
        at: [i32; 2],
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.pan_center(at.map(f64::from), window, cx);
    }

    pub(super) fn intended_center(&self) -> [f64; 2] {
        match self.motion.map(|m| m.movement) {
            Some(Movement::Pan { to, .. }) => to,
            _ => self.camera.center,
        }
    }

    pub(super) fn pan_center(
        &mut self,
        to: [f64; 2],
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let from = self.camera.center;
        // Don't sweep across thousands of unloaded tiles when jumping to a distant structure.
        let viewport = self.camera.bounds.size;
        let nearby = (to[0] - from[0]).abs()
            <= f64::from(f32::from(viewport.width)) * self.camera.scale
            && (to[1] - from[1]).abs() <= f64::from(f32::from(viewport.height)) * self.camera.scale;
        self.navigate(Movement::Pan { from, to }, nearby && from != to, window, cx);
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/lab/src/seed_map/navigation/motion.rs"]
mod tests;
