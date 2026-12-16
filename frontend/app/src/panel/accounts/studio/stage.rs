// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Camera controls and the player canvas.
use super::{Orbit, Studio};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Context, CursorStyle, DesignIcon, Div, FontWeight, MouseButton, MouseMoveEvent, ObjectFit,
    ScrollEvent, StyledImage, Window, div, h_flex, img, library, px, v_flex,
};

impl Studio {
    pub(super) fn stage(&self, cx: &Context<'_, Self>) -> Div {
        let name = self.preset.or(self.name.as_deref()).unwrap_or("Steve");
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
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|studio, event: &axlauncher_ui::MouseDownEvent, _, cx| {
                    studio.drag = Some((event.position, studio.orbit));
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(Self::rotate))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release))
            .on_scroll(cx.listener(Self::zoom))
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
                    .child(name.to_owned()),
            )
            .child(stage)
            .child(self.orbit_controls(cx))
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

    fn turn(
        id: &'static str,
        icon: DesignIcon,
        label: &'static str,
        angle: f32,
        cx: &Context<'_, Self>,
    ) -> axlauncher_ui::Button {
        library::icon_button(id, icon, tr(cx, label), cx).on_click(cx.listener(
            move |studio, _, _, cx| {
                studio.orbit.yaw += angle;
                studio.redraw(cx);
            },
        ))
    }

    fn orbit_controls(&self, cx: &Context<'_, Self>) -> Div {
        let (icon, key) = if self.paused {
            (DesignIcon::Play, "studio.play")
        } else {
            (DesignIcon::Pause, "studio.pause")
        };
        let pause = library::icon_button("toggle-idle", icon, tr(cx, key), cx).on_click(
            cx.listener(|studio, _, _, cx| {
                studio.paused = !studio.paused;
                studio.redraw(cx);
            }),
        );
        h_flex()
            .gap_2()
            .child(Self::turn(
                "turn-left",
                DesignIcon::ChevronLeft,
                "studio.left",
                -std::f32::consts::FRAC_PI_4,
                cx,
            ))
            .when(!cx.reduce_motion(), |row| row.child(pause))
            .child(
                library::icon_button(
                    "reset-view",
                    DesignIcon::RotateCcw,
                    tr(cx, "studio.reset"),
                    cx,
                )
                .on_click(cx.listener(|studio, _, _, cx| {
                    studio.orbit = Orbit::default();
                    studio.redraw(cx);
                })),
            )
            .child(Self::turn(
                "turn-right",
                DesignIcon::ChevronRight,
                "studio.right",
                std::f32::consts::FRAC_PI_4,
                cx,
            ))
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

    fn zoom(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        let delta = event.delta.pixel_delta(window.rem_size()).y / window.rem_size();
        self.orbit.zoom = (self.orbit.zoom * 1.1_f32.powf(delta)).clamp(0.65, 1.8);
        self.redraw(cx);
        cx.stop_propagation();
    }
}
