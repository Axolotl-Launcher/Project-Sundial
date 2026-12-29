// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The hover state and fade of a Quick Play row and its play action.

use axlauncher_ui as gpui;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    App, Div, ElementId, IntoElement, SharedString, Stateful, SurfaceLevels, Window, h_flex, px,
};

/// Transition duration for recent instance rows.
const ROW_TRANSITION: std::time::Duration = std::time::Duration::from_millis(160);

#[derive(IntoElement)]
pub(super) struct QuickRow {
    pub(super) row: Stateful<Div>,
    pub(super) action: Div,
    pub(super) group: SharedString,
}

impl axlauncher_ui::RenderOnce for QuickRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        use axlauncher_ui::kit::base::{Transition, TransitionState};
        let hover = window.use_keyed_state(
            (ElementId::Name(self.group.clone()), "hover"),
            cx,
            |_, _| false,
        );
        let motion = window.use_keyed_state(
            (ElementId::Name(self.group.clone()), "motion"),
            cx,
            |_, _| TransitionState::<f32>::default(),
        );
        let motion = motion.read(cx).clone();
        let amount = motion
            .sample(
                f32::from(*hover.read(cx)),
                Transition::new(ROW_TRANSITION),
                window,
                cx,
            )
            .value;
        let opacity = 0.72 * amount;
        self.row
            .bg(SurfaceLevels::current(cx).raised.opacity(opacity))
            .child(
                self.action
                    .opacity(amount)
                    .when(amount <= 0., |action| action.invisible()),
            )
            .on_hover(move |over, window, cx| {
                hover.update(cx, |value, _| *value = *over);
                window.refresh();
            })
    }
}

pub(super) fn row_action(play: impl IntoElement) -> Div {
    h_flex()
        .w(px(108.))
        .flex_shrink_0()
        .justify_end()
        .child(play)
}
