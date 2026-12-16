// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The map overlay follows the camera of the last completed frame, including on slow devices.
use super::Camera;
use std::time::Instant;

const DESCENT_SECONDS: f32 = 0.42;
// Keep the map opaque until the first underground frame can replace it.
const REVEAL: f32 = 0.27;
const ASCENT_SECONDS: f32 = 0.52;

#[derive(Clone, Copy, PartialEq)]
pub(in crate::lab) struct Depth(f32);

fn smooth(value: f32) -> f32 {
    let t = value.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Depth {
    pub fn surface_opacity(self) -> f32 {
        1. - smooth((self.0 - REVEAL) / 0.4)
    }

    pub fn labels(self) -> f32 {
        1. - smooth(self.0 / 0.22)
    }

    pub fn controls(self) -> f32 {
        smooth((self.0 - 0.68) / 0.32)
    }

    pub fn magnification(self) -> f64 {
        2.0_f64.powf(2.4 * f64::from(smooth(self.0 / 0.76)))
    }

    pub(super) fn camera(self, destination: Camera) -> Camera {
        if self.0 >= 1. {
            return destination;
        }
        let remaining = 1. - smooth((self.0 - 0.16) / 0.84);
        let mut camera = destination;
        let [dx, _, dz] = destination.forward();
        let lift = f64::from(remaining);
        camera.at[1] += 52. * lift * lift;
        let glide = 5. * lift * (1. - lift);
        camera.at[0] -= f64::from(dx) * glide;
        camera.at[2] -= f64::from(dz) * glide;
        let tilt = 1. - smooth((self.0 - 0.37) / 0.61);
        camera.pitch += (-std::f32::consts::FRAC_PI_2 - destination.pitch) * tilt;
        // Return to north-up by the shortest arc after free flight.
        let north = std::f32::consts::PI - destination.yaw.rem_euclid(std::f32::consts::TAU);
        camera.yaw += north * tilt;
        camera
    }
}

pub(super) struct Flight {
    depth: Depth,
    descending: bool,
    started: Instant,
    last: Option<Instant>,
}

impl Flight {
    pub fn new(reduced: bool) -> Self {
        Self {
            depth: Depth(if reduced { 1. } else { 0. }),
            descending: true,
            started: Instant::now(),
            last: None,
        }
    }

    pub fn descending(&self) -> bool {
        self.descending
    }

    pub fn depth(&self) -> Depth {
        self.depth
    }

    pub fn surface(&self, now: Instant) -> (Depth, bool) {
        if !self.descending || self.depth.0 >= REVEAL {
            return (self.depth, false);
        }
        let elapsed = now.saturating_duration_since(self.started).as_secs_f32();
        let progress = (elapsed / DESCENT_SECONDS).min(REVEAL);
        (Depth(self.depth.0.max(progress)), progress < REVEAL)
    }

    pub fn at_surface(&self) -> bool {
        self.depth.0 == 0.
    }

    pub fn active(&self) -> bool {
        if self.descending {
            self.depth.0 < 1.
        } else {
            !self.at_surface()
        }
    }

    pub fn aim(&mut self, descending: bool, now: Instant) {
        if self.descending != descending {
            self.descending = descending;
            self.started = now;
            self.last = Some(now);
        }
    }

    pub fn next(&mut self, now: Instant) -> Depth {
        let (surface, _) = self.surface(now);
        let Some(last) = self.last.replace(now) else {
            return surface;
        };
        let elapsed = now.saturating_duration_since(last).as_secs_f32().min(0.065);
        let delta = if self.descending {
            elapsed / DESCENT_SECONDS
        } else {
            -elapsed / ASCENT_SECONDS
        };
        let next = (self.depth.0 + delta).clamp(0., 1.);
        Depth(if self.descending {
            next.max(surface.0)
        } else {
            next
        })
    }

    pub fn present(&mut self, depth: Depth, reduced: bool) -> bool {
        let previous = self.depth.0;
        if reduced {
            self.depth = Depth(f32::from(u8::from(self.descending)));
        } else if (self.descending && depth.0 > previous)
            || (!self.descending && depth.0 < previous)
        {
            self.depth = depth;
        }
        self.depth.0 != previous
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/lab/src/lab/underground/flight.rs"]
mod tests;
