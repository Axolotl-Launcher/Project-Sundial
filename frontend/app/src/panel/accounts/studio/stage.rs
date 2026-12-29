// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Camera controls and the player canvas.
use super::{Orbit, Studio, retained};
use crate::i18n::{interpolate, tr};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AppContext, Context, CursorStyle, Div, FontWeight, MouseButton, MouseMoveEvent, ObjectFit,
    RenderImage, StyledImage, Window, div, img, library, px, v_flex,
};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Minimum delay of the studio stage timer.
const MIN_TIMER: std::time::Duration = Duration::from_millis(1);

/// Room the stage leaves at its start for the slot column.
const SLOT_COLUMN_SPACE: axlauncher_ui::Pixels = px(96.);

impl axlauncher_ui::Render for Studio {
    fn render(
        &mut self,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> impl axlauncher_ui::IntoElement {
        self.stage(cx)
    }
}

pub(super) struct Turn {
    start: Instant,
    from: f32,
    angle: f32,
}

impl super::AccountsPanel {
    pub(super) fn show_back(&self, cx: &mut Context<'_, Self>) {
        self.appearance
            .studio
            .update(cx, |studio, cx| studio.turn_to_back(cx));
    }
}

impl Studio {
    pub(super) fn frame(&mut self, cx: &mut Context<'_, Self>) {
        self.wake = None;
        self.dirty = false;
        let skin = self.skin.clone();
        let equipment = self.equipment.clone();
        self.advance_turn(cx.reduce_motion());
        let orbit = self.orbit;
        let animated = !cx.reduce_motion();
        if animated {
            self.time += self.clock.elapsed().as_secs_f32().min(0.1);
        }
        self.clock = Instant::now();
        let time = self.time;
        let renderer = std::mem::take(&mut self.preview_renderer);
        let job = cx.background_spawn(async move { renderer.frame(skin, equipment, orbit, time) });
        self.render_task = Some(cx.spawn(async move |view, cx| {
            let frame = job.await;
            view.update(cx, |studio, cx| studio.present(frame, animated, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Preview closed"));
        }));
    }

    fn present(
        &mut self,
        (renderer, image): (retained::Preview, Arc<RenderImage>),
        animated: bool,
        cx: &mut Context<'_, Self>,
    ) {
        self.discard_frame(cx);
        self.preview_renderer = renderer;
        self.image = Some(image);
        self.render_task = None;
        cx.notify();
        if self.dirty {
            self.frame(cx);
            return;
        }
        if !animated {
            return;
        }
        let interval = if self.turn.is_some() || self.drag.is_some() {
            16
        } else {
            40
        };
        let remaining = Duration::from_millis(interval).saturating_sub(self.clock.elapsed());
        let delay = cx.background_executor().timer(remaining.max(MIN_TIMER));
        self.wake = Some(cx.spawn(async move |view, cx| {
            delay.await;
            view.update(cx, |studio, cx| studio.redraw(cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Preview closed"));
        }));
    }

    fn turn_to_back(&mut self, cx: &mut Context<'_, Self>) {
        let from = self.orbit.yaw;
        let angle = std::f32::consts::PI - from.rem_euclid(std::f32::consts::TAU);
        if angle.abs() > 0.65 {
            self.turn = Some(Turn {
                start: Instant::now(),
                from,
                angle,
            });
            self.redraw(cx);
        }
    }

    pub(super) fn advance_turn(&mut self, reduced: bool) {
        let Some(turn) = &self.turn else {
            return;
        };
        let t = if reduced {
            1.
        } else {
            (turn.start.elapsed().as_secs_f32() / 0.38).min(1.)
        };
        self.orbit.yaw = turn.from + turn.angle * (1. - (1. - t).powi(3));
        if t >= 1. {
            self.turn = None;
        }
    }

    pub(super) fn stage(&self, cx: &Context<'_, Self>) -> Div {
        let name = match &self.preview_name {
            Some(name) => interpolate(tr(cx, "studio.trying"), &[("name", name)]),
            None => self.name.clone().unwrap_or_else(|| "Steve".to_owned()),
        };
        let stage = div()
            .id("model-stage")
            .debug_selector(|| "model-stage".into())
            .flex_1()
            .min_h_0()
            .ml(SLOT_COLUMN_SPACE)
            .relative()
            .overflow_hidden()
            .cursor(if self.drag.is_some() {
                CursorStyle::ClosedHand
            } else {
                CursorStyle::OpenHand
            })
            .on_mouse_down(MouseButton::Left, cx.listener(Self::grab))
            .on_mouse_move(cx.listener(Self::rotate))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release))
            .when_some(self.image.clone(), |stage, frame| {
                stage.child(
                    img(frame)
                        .absolute()
                        .inset_0()
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                )
            });
        v_flex()
            .size_full()
            .rounded(px(24.))
            .bg(library::surface(cx))
            .pt_8()
            .pb_3()
            .gap_2()
            .child(
                div()
                    .max_w_full()
                    .px_10()
                    .truncate()
                    .text_size(px(30.))
                    .line_height(px(40.))
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .child(name),
            )
            .child(stage)
    }

    fn release(
        &mut self,
        _: &axlauncher_ui::MouseUpEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.drag.take().is_some() {
            cx.notify();
        }
    }

    fn grab(
        &mut self,
        event: &axlauncher_ui::MouseDownEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.turn = None;
        if event.click_count == 2 {
            self.drag = None;
            self.orbit = Orbit::default();
            self.redraw(cx);
            return;
        }
        self.drag = Some((event.position, self.orbit));
        cx.notify();
    }

    fn rotate(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        let Some((origin, orbit)) = self.drag else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.drag = None;
            return;
        }
        let delta = event.position - origin;
        self.orbit.yaw = orbit.yaw + f32::from(delta.x) * 0.012;
        self.orbit.pitch = (orbit.pitch + f32::from(delta.y) * 0.009).clamp(-1.35, 1.35);
        self.redraw(cx);
    }
}
