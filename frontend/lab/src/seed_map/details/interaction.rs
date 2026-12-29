// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Pointer gestures always start from the pose on screen, even when the
//! renderer is still working on the last movement of a previous drag.

use super::{
    Inspector, Orbit,
    projection::{self, PinHit, Pins, Target},
};
use axlauncher_ui::{
    Context, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent,
    Window,
};

const CLICK_SLOP: f32 = 4.;

#[derive(Clone, Copy)]
pub(super) struct Drag {
    origin: Point<Pixels>,
    orbit: Orbit,
    button: MouseButton,
    moved: bool,
}

impl Drag {
    fn delta(self, position: Point<Pixels>) -> [f32; 2] {
        let delta = position - self.origin;
        [f32::from(delta.x), f32::from(delta.y)]
    }

    fn beyond_slop(self, position: Point<Pixels>) -> bool {
        let [dx, dy] = self.delta(position);
        dx.hypot(dy) > CLICK_SLOP
    }
}

/// A different zoom, slice or focus is an explicit change. Never undo it
/// by taking the pivot or orientation from an unrelated image.
fn same_view(current: Orbit, shown: Orbit) -> bool {
    current
        == Orbit {
            pan: current.pan,
            yaw: current.yaw,
            pitch: current.pitch,
            ..shown
        }
}

fn grab_pose(frame: &projection::Preview, button: MouseButton) -> Orbit {
    let mut orbit = frame.orbit;
    if button == MouseButton::Left && !orbit.plan {
        orbit.pan = frame.rotation_pan;
    }
    orbit
}

impl Inspector {
    pub(super) fn start(
        &mut self,
        event: &MouseDownEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.drag.is_some() {
            return;
        }
        let mut orbit = self.orbit;
        if let Some(frame) = self
            .frame
            .as_ref()
            .filter(|frame| same_view(orbit, frame.orbit))
        {
            // Freeze the visible pose. A click resumes the pending redraw, a
            // drag replaces it. The old task must never present over either.
            self.rendering = None;
            orbit = grab_pose(frame, event.button);
        }
        self.hover = None;
        self.drag = Some(Drag {
            origin: event.position,
            orbit,
            button: event.button,
            moved: false,
        });
        cx.notify();
    }

    pub(super) fn rotate(
        &mut self,
        event: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(mut drag) = self.drag else {
            self.hover_pin(self.pin_hit(event.position), cx);
            return;
        };
        if event.pressed_button != Some(drag.button) || !same_view(self.orbit, drag.orbit) {
            self.end_drag(cx);
            return;
        }
        if !drag.moved && !drag.beyond_slop(event.position) {
            return;
        }
        drag.moved = true;
        self.drag = Some(drag);
        let [dx, dy] = drag.delta(event.position);
        self.orbit = drag.orbit;
        if drag.button == MouseButton::Right || drag.orbit.plan {
            self.pan_by([dx, dy]);
        } else {
            // A drag spanning the viewport height turns the model once.
            let height = f32::from(self.preview.get().size.height).max(1.);
            let radians = std::f32::consts::TAU / height;
            self.orbit.yaw -= dx * radians;
            self.orbit.pitch = (drag.orbit.pitch + dy * radians).clamp(-1.56, 1.56);
        }
        self.redraw(cx);
    }

    pub(super) fn end_drag(&mut self, cx: &mut Context<'_, Self>) {
        self.drag = None;
        if self.rendering.is_none()
            && self
                .frame
                .as_ref()
                .is_some_and(|frame| frame.orbit != self.orbit)
        {
            self.redraw(cx);
        }
        cx.notify();
    }

    pub(super) fn release(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(drag) = self.drag.filter(|drag| event.button == drag.button) else {
            return;
        };
        self.end_drag(cx);
        if event.button != MouseButton::Left
            || drag.moved
            || drag.beyond_slop(event.position)
            || !self.preview.get().contains(&event.position)
        {
            return;
        }
        match self.pin_hit(event.position).map(|hit| hit.target) {
            Some(Target::Container(id)) => self.open_container(id, window, cx),
            Some(Target::Landmark(id)) => self.show_pins(Pins::Landmarks(id), cx),
            None => {}
        }
    }

    fn pixel_ratio(&self) -> f32 {
        projection::WIDTH as f32 / f32::from(self.preview.get().size.width).max(1.)
    }

    fn pin_hit(&self, position: Point<Pixels>) -> Option<PinHit> {
        let local = position - self.preview.get().origin;
        let at = [local.x, local.y].map(|value| f32::from(value) * self.pixel_ratio());
        projection::pin_at(&self.frame.as_ref()?.hits, at)
    }

    fn pan_by(&mut self, delta: [f32; 2]) {
        let Some(layout) = &self.layout else { return };
        let delta = delta.map(|v| v * self.pixel_ratio());
        self.orbit.pan = projection::panned(layout, self.orbit, delta);
    }

    pub(super) fn zoom(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        cx.stop_propagation();
        if self.drag.is_some() {
            return;
        }
        let delta = event.delta.pixel_delta(window.rem_size()).y / window.rem_size();
        let zoom = (self.orbit.zoom * 1.12_f32.powf(delta)).clamp(0.2, 40.);
        // Keep the world point beneath the wheel cursor fixed. The next
        // rotation still uses the point at the centre of the resulting view.
        let offset = event.position - self.preview.get().center();
        let shift = self.orbit.zoom / zoom - 1.;
        self.pan_by([f32::from(offset.x) * shift, f32::from(offset.y) * shift]);
        self.orbit.zoom = zoom;
        self.redraw(cx);
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/lab/src/seed_map/details/interaction.rs"]
mod tests;
