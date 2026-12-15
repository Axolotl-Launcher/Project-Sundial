// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Common page layout for instance upgrades and exports.
use crate::prelude::*;
use crate::{
    ActiveTheme, App, Button, Context, DesignIcon, DismissEvent, Div, EventEmitter, FontWeight,
    Icon, SharedString, div, h_flex,
    library::{self, Tone, button},
    px, v_flex,
};

pub fn header<T: EventEmitter<DismissEvent> + 'static>(
    name: &str,
    title: &'static str,
    icon: DesignIcon,
    cx: &Context<'_, T>,
) -> Div {
    let back = button("workflow-back", Tone::Plain, cx)
        .icon(DesignIcon::ChevronLeft)
        .label(name.to_owned())
        .tooltip(name.to_owned())
        .px_0()
        .min_w_0()
        .max_w_full()
        .debug_selector(|| "workflow-back".into())
        .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)));
    v_flex()
        .w_full()
        .gap_2()
        .flex_shrink_0()
        .child(h_flex().min_w_0().child(back))
        .child(
            h_flex()
                .gap_3()
                .child(
                    Icon::new(icon)
                        .size(px(23.))
                        .text_color(cx.theme().muted_foreground),
                )
                .child(
                    div()
                        .text_size(px(23.))
                        .font_weight(FontWeight::BOLD)
                        .child(title),
                ),
        )
}

pub fn page() -> Div {
    v_flex()
        .size_full()
        .min_h_0()
        .min_w_0()
        .max_w(px(1024.))
        .mx_auto()
        .px_6()
        .pt_3()
        .pb_5()
        .gap_4()
}

pub fn footer(cx: &App) -> Div {
    h_flex()
        .w_full()
        .flex_shrink_0()
        .gap_2()
        .pt_3()
        .border_t_1()
        .border_color(cx.theme().border)
}

pub fn dismiss<T: EventEmitter<DismissEvent> + 'static>(
    label: impl Into<SharedString>,
    done: bool,
    cx: &Context<'_, T>,
) -> Button {
    let tone = if done { Tone::Strong } else { Tone::Plain };
    button("workflow-close", tone, cx)
        .label(label)
        .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)))
}

pub fn steps(step: usize, labels: [&'static str; 3], cx: &App) -> Div {
    let mut row = h_flex().w_full().gap_2().flex_shrink_0().py_2();
    for (index, label) in labels.into_iter().enumerate() {
        row = row.child(step_label(index, step, label, cx));
    }
    row
}

fn step_label(index: usize, step: usize, label: &'static str, cx: &App) -> Div {
    let active = step.min(2) == index;
    let accent = crate::SurfaceLevels::current(cx);
    let color = if step > index {
        cx.theme().success
    } else if active {
        accent.accent_text
    } else {
        cx.theme().muted_foreground
    };
    let number = h_flex()
        .size(px(24.))
        .rounded_full()
        .justify_center()
        .text_color(color)
        .bg(if active {
            accent.accent_soft
        } else {
            library::surface(cx)
        })
        .when(step <= index, |v| v.child((index + 1).to_string()))
        .when(step > index, |v| {
            v.child(Icon::new(DesignIcon::Check).size(px(14.)))
        });
    h_flex()
        .flex_1()
        .gap_2()
        .min_w_0()
        .text_sm()
        .child(number)
        .child(
            div()
                .truncate()
                .text_color(if active {
                    cx.theme().foreground
                } else {
                    cx.theme().muted_foreground
                })
                .child(label),
        )
        .when(index < 2, |v| {
            v.child(div().flex_1().h(px(1.)).bg(cx.theme().border))
        })
}
