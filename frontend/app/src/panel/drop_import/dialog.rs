// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{cell::Cell, rc::Rc};

use axlauncher_ui::kit::base::{Presence, Transition};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, ElementId, ExternalPaths, Pixels, Point, QuietDialog, Window, anchored,
    deferred, div, mode, motion, open_quiet_dialog, px, v_flex,
};

use crate::i18n::tr;

const SHAKE_DISTANCE: Pixels = px(4.);

pub(crate) fn open(
    title: &'static str,
    window: &mut Window,
    cx: &mut App,
    build: impl Fn(QuietDialog, &mut Window, &mut App) -> QuietDialog + 'static,
) {
    let rejections = Rc::new(Cell::new(0_usize));
    open_quiet_dialog(window, cx, move |dialog, window, cx| {
        let count = rejections.get();
        let mut header = v_flex().gap_1().child(tr(cx, title));
        if count > 0 {
            header = header.child(
                div()
                    .debug_selector(|| "import-busy".into())
                    .text_sm()
                    .text_color(cx.theme().danger)
                    .child(tr(cx, "drop.busy")),
            );
        }
        if cx.has_active_drag() {
            header = header.child(reject_drop(&rejections, window));
        }
        let dialog = dialog.title(header).offset_x(shake(count, window, cx));
        build(dialog, window, cx)
    });
}

fn reject_drop(rejections: &Rc<Cell<usize>>, window: &Window) -> impl IntoElement {
    let viewport = window.viewport_size();
    let rejections = rejections.clone();
    let target = div()
        .id("import-reject-drop")
        .w(viewport.width)
        .h(viewport.height)
        .on_drop(move |_: &ExternalPaths, window, cx| {
            cx.stop_propagation();
            rejections.set(rejections.get().wrapping_add(1));
            window.refresh();
        });
    deferred(anchored().position(Point::default()).child(target))
}

fn shake(count: usize, window: &mut Window, cx: &mut App) -> Pixels {
    if count == 0 || mode::reduced_motion(cx) {
        return px(0.);
    }
    let t = Presence::new(ElementId::from(("import-shake", count)), true)
        .transition(Transition::new(motion::ENTER_DURATION))
        .sample(window, cx)
        .progress;
    SHAKE_DISTANCE * (std::f32::consts::TAU * 2. * t).sin() * (1. - t)
}
