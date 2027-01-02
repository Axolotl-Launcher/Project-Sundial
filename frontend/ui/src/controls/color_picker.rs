// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{cell::Cell, rc::Rc};

use gpui_kit::{base::ElementExt as _, prelude::FluentBuilder};

use crate::{
    Bounds, Context, Div, EventEmitter, Hsla, InteractiveElement, IntoElement, MouseButton,
    MouseMoveEvent, ParentElement, Pixels, Point, Render, SharedString, StatefulInteractiveElement,
    Styled, Window, div, h_flex, hsla, linear_color_stop, linear_gradient, px, relative, rgb,
    v_flex,
};

#[derive(Clone, Copy)]
struct Hsv {
    hue: f32,
    saturation: f32,
    value: f32,
}

impl Hsv {
    fn from_rgb([r, g, b]: [u8; 3], previous_hue: f32) -> Self {
        let hsl = Hsla::from(rgb(u32::from_be_bytes([0, r, g, b])));
        let value = hsl.l + hsl.s * hsl.l.min(1. - hsl.l);
        let saturation = if value > 0. {
            2. * (1. - hsl.l / value)
        } else {
            0.
        };
        Self {
            hue: if saturation > 0. { hsl.h } else { previous_hue },
            saturation,
            value,
        }
    }

    fn rgb(self) -> [u8; 3] {
        let pure = hue_color(self.hue).to_rgb();
        [pure.r, pure.g, pure.b].map(|channel| {
            let value = self.value * (1. - self.saturation * (1. - channel));
            (value * 255.).round() as u8
        })
    }
}

fn hue_color(hue: f32) -> Hsla {
    hsla(hue, 1., 0.5, 1.)
}

#[derive(Clone, Copy)]
enum Area {
    Hue,
    Saturation,
}

pub struct ColorPicked(pub [u8; 3]);

pub struct ColorPicker {
    hsv: Hsv,
    drag: Option<(Area, Bounds<Pixels>)>,
    hue_label: SharedString,
    saturation_label: SharedString,
}

impl EventEmitter<ColorPicked> for ColorPicker {}

impl ColorPicker {
    pub fn new(
        rgb: [u8; 3],
        hue_label: impl Into<SharedString>,
        saturation_label: impl Into<SharedString>,
    ) -> Self {
        Self {
            hsv: Hsv::from_rgb(rgb, 0.),
            drag: None,
            hue_label: hue_label.into(),
            saturation_label: saturation_label.into(),
        }
    }

    pub fn set_rgb(&mut self, rgb: [u8; 3], cx: &mut Context<'_, Self>) {
        if self.hsv.rgb() != rgb {
            self.hsv = Hsv::from_rgb(rgb, self.hsv.hue);
            cx.notify();
        }
    }

    fn pick(&mut self, point: Point<Pixels>, cx: &mut Context<'_, Self>) {
        let Some((area, bounds)) = self.drag else {
            return;
        };
        if bounds.size.width <= px(0.) || bounds.size.height <= px(0.) {
            return;
        }
        let x = ((point.x - bounds.left()) / bounds.size.width).clamp(0., 1.);
        match area {
            Area::Hue => self.hsv.hue = x,
            Area::Saturation => {
                self.hsv.saturation = x;
                self.hsv.value = ((bounds.bottom() - point.y) / bounds.size.height).clamp(0., 1.);
            }
        }
        cx.emit(ColorPicked(self.hsv.rgb()));
        cx.notify();
    }

    fn track(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        if event.pressed_button == Some(MouseButton::Left) {
            self.pick(event.position, cx);
        } else {
            self.drag = None;
        }
    }

    fn area(&self, area: Area, cx: &Context<'_, Self>) -> impl IntoElement + use<> {
        let bounds = Rc::new(Cell::new(Bounds::default()));
        let painted = bounds.clone();
        let (id, label, body, x, y) = match area {
            Area::Hue => (
                "color-hue",
                self.hue_label.clone(),
                hue_bar(),
                self.hsv.hue,
                0.5,
            ),
            Area::Saturation => (
                "color-saturation",
                self.saturation_label.clone(),
                saturation_plane(self.hsv.hue),
                self.hsv.saturation,
                1. - self.hsv.value,
            ),
        };
        div()
            .id(id)
            .relative()
            .w_full()
            .flex_shrink_0()
            .cursor_pointer()
            .debug_selector(move || id.into())
            .aria_label(label)
            .on_prepaint(move |rect, _, _| painted.set(rect))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |picker, event: &crate::MouseDownEvent, _, cx| {
                    picker.drag = Some((area, bounds.get()));
                    picker.pick(event.position, cx);
                    cx.stop_propagation();
                }),
            )
            .child(body)
            .child(indicator(x, y))
    }
}

impl Render for ColorPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        v_flex()
            .w_full()
            .gap_3()
            .px_1()
            .on_mouse_move(cx.listener(Self::track))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|picker, _, _, _| picker.drag = None),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|picker, _, _, _| picker.drag = None),
            )
            .child(self.area(Area::Saturation, cx))
            .child(self.area(Area::Hue, cx))
    }
}

fn indicator(x: f32, y: f32) -> Div {
    div()
        .absolute()
        .left(relative(x))
        .top(relative(y))
        .ml(px(-7.))
        .mt(px(-7.))
        .size(px(14.))
        .rounded_full()
        .border_1()
        .border_color(rgb(0))
        .child(
            div()
                .size_full()
                .rounded_full()
                .border_2()
                .border_color(rgb(0xffffff)),
        )
}

fn hue_bar() -> Div {
    h_flex().w_full().h_4().children((0..6).map(|index| {
        let stop = |i: i32, position| linear_color_stop(hue_color(i as f32 / 6.), position);
        div()
            .h_full()
            .flex_1()
            .when(index == 0, |bar| bar.rounded_l_full())
            .when(index == 5, |bar| bar.rounded_r_full())
            .bg(linear_gradient(90., stop(index, 0.), stop(index + 1, 1.)))
    }))
}

fn saturation_plane(hue: f32) -> Div {
    let white = Hsla::from(rgb(0xffffff));
    let black = Hsla::from(rgb(0));
    div()
        .relative()
        .w_full()
        .h(px(140.))
        .rounded_lg()
        .bg(hue_color(hue))
        .child(div().absolute().inset_0().rounded_lg().bg(linear_gradient(
            90.,
            linear_color_stop(white, 0.),
            linear_color_stop(white.opacity(0.), 1.),
        )))
        .child(div().absolute().inset_0().rounded_lg().bg(linear_gradient(
            180.,
            linear_color_stop(black.opacity(0.), 0.),
            linear_color_stop(black, 1.),
        )))
}

#[cfg(test)]
#[path = "../../../../tests/frontend/ui/src/controls/color_picker.rs"]
mod tests;
