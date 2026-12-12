// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The map canvas element, its input wiring and marker hit testing.

use super::{Camera, Lab, popup::Pick};
use axlauncher_core::desktop::seed_map::{Feature, Marker};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    App, Bounds, Context, CursorStyle, DispatchPhase, IntoElement, MouseButton, MouseMoveEvent,
    Pixels, Point, Window, canvas, div,
};

/// The original map enlarges POI icons by half when closer than 4 blocks per pixel.
pub(super) fn icon_scale(scale: f64) -> f32 {
    if scale < 4. { 1.5 } else { 1. }
}

impl Lab {
    /// Markers of the current level whose tiles touch the view, in stable tile order.
    pub(super) fn markers(&self) -> Vec<Marker> {
        let level = self.camera.level();
        let mut regions = self
            .tiles
            .cache
            .iter()
            .filter(|(key, _)| key.scale == level && !key.preview)
            .filter(|(key, _)| {
                self.camera
                    .tile_bounds(**key)
                    .intersects(&self.camera.bounds)
            })
            .collect::<Vec<_>>();
        regions.sort_unstable_by_key(|(key, _)| (key.x, key.z));
        let padded = self.camera.bounds.dilate(axlauncher_ui::px(28.));
        regions
            .into_iter()
            .flat_map(|(_, tile)| tile.markers.iter().copied())
            .filter(|marker| padded.contains(&self.camera.screen(marker.at)))
            .collect()
    }

    /// Structures within 13 px (scaled with the icons) of the pointer, spawn within 14 px.
    pub(super) fn marker_at(&self, point: Point<Pixels>) -> Option<Marker> {
        let scale = icon_scale(self.camera.scale);
        let distance = |m: &Marker| {
            let delta = self.camera.screen(m.at) - point;
            f32::from(delta.x).hypot(f32::from(delta.y))
        };
        let reach = |m: &Marker| match m.kind {
            Feature::SlimeChunk => 13.,
            Feature::Spawn => 14. * scale,
            _ => 13. * scale,
        };
        let structures = self.mode == super::mode::Mode::Structures;
        self.markers()
            .into_iter()
            .filter(|m| (structures || m.kind == Feature::Spawn) && !self.projected(*m))
            .filter(|m| distance(m) <= reach(m))
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
    }

    pub(super) fn selected_marker(&self) -> Option<Marker> {
        match self.pick {
            Pick::Feature(marker) => Some(marker),
            _ => None,
        }
    }

    pub(super) fn stage(&self, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        let cursor = if self.drag.is_some() {
            CursorStyle::ClosedHand
        } else if self.chrome.measuring {
            CursorStyle::Crosshair
        } else {
            CursorStyle::OpenHand
        };
        div()
            .id("seed-map")
            .absolute()
            .inset_0()
            .overflow_hidden()
            .cursor(cursor)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::start))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::start))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::release))
            .on_mouse_up_out(MouseButton::Right, cx.listener(Self::release))
            .on_mouse_move(cx.listener(Self::track))
            .on_hover(cx.listener(Self::hover))
            .on_scroll(cx.listener(Self::scroll))
            .on_pinch(cx.listener(Self::pinch))
            .child(self.surface(cx))
    }

    fn hover(&mut self, over: &bool, _: &mut Window, cx: &mut Context<'_, Self>) {
        if !over && self.drag.is_none() {
            self.pointer = None;
            cx.notify();
        }
    }

    fn resize(&mut self, area: &Bounds<Pixels>, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.camera.bounds = *area;
        self.camera.density = window.scale_factor();
        self.refresh(cx);
    }

    fn surface(&self, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        let camera = self.camera;
        let resize = cx.listener(Self::resize);
        let view = cx.entity();
        let drag = self.drag.as_ref().map(|_| cx.listener(Self::track));
        canvas(
            move |area, window, cx| {
                resize_if_needed(camera, area, window, cx, resize);
            },
            move |area, (), window, cx| {
                view.read(cx).paint(window, cx);
                drag.into_iter()
                    .for_each(|listen| capture_motion(area, window, listen));
            },
        )
        .size_full()
    }
}

fn resize_if_needed(
    camera: Camera,
    area: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
    resize: impl FnOnce(&Bounds<Pixels>, &mut Window, &mut App) + 'static,
) {
    if camera.bounds != area || camera.density != window.scale_factor() {
        window.defer(cx, move |window, cx| resize(&area, window, cx));
    }
}

fn capture_motion(
    area: Bounds<Pixels>,
    window: &mut Window,
    drag: impl Fn(&MouseMoveEvent, &mut Window, &mut App) + 'static,
) {
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture && !area.contains(&event.position) {
            drag(event, window, cx);
        }
    });
}
