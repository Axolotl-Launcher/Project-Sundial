// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Camera controls and the player canvas.
use super::{Orbit, Studio};
use crate::i18n::{interpolate, tr};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Context, CursorStyle, Div, FontWeight, MouseButton, MouseMoveEvent, ObjectFit, StyledImage,
    Window, div, img, library, px, v_flex,
};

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
    start: std::time::Instant,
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
    fn turn_to_back(&mut self, cx: &mut Context<'_, Self>) {
        let from = self.orbit.yaw;
        let angle = std::f32::consts::PI - from.rem_euclid(std::f32::consts::TAU);
        if angle.abs() > 0.65 {
            self.turn = Some(Turn {
                start: std::time::Instant::now(),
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
            .w_full()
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
            .rounded(px(18.))
            .bg(library::surface(cx))
            .items_center()
            .pt_5()
            .pb_3()
            .gap_2()
            .child(
                div()
                    .max_w_full()
                    .px_4()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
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
