// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A source link centres one container in the existing plan or 3D view.

use crate::seed_map::details::{
    Action, Inspector, Tab,
    projection::{self, Pins, Target, WIDTH},
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, Context, Label, SurfaceLevels, Window, div,
    kit::base::{Presence, Transition},
    motion, px, rgb,
};

impl Inspector {
    pub(in crate::seed_map::details) fn locate_loot(
        &mut self,
        id: u32,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let cut = self.orbit.cut;
        if !self.align_container(id, cx) {
            return;
        }
        if self.orbit.cut != cut {
            self.reset_slice(window, cx);
        }
        self.set_tab(Tab::Layout, cx);
        self.redraw(cx);
    }

    pub(in crate::seed_map::details) fn align_container(
        &mut self,
        id: u32,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        let Some(layout) = &self.layout else {
            return false;
        };
        let mut orbit = self.orbit;
        if self.loot.filter.rare && self.chosen_container(cx).is_none() {
            orbit.pins = Pins::Rare;
        }
        let Some((next, piece)) = projection::locate_container(layout, orbit, id) else {
            return false;
        };
        if !self.part_order.contains(&piece) {
            self.clear_filter();
        }
        self.reveal_part(Some(piece));
        if self.orbit.focus != next.focus {
            cx.emit(Action::Focus(next.focus));
        }
        self.orbit = next;
        true
    }

    /// Begin the cue on the first frame that actually contains the new pin.
    pub(in crate::seed_map::details) fn located_pin(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        let id = self.orbit.tracked?;
        let hit = self
            .frame
            .as_ref()?
            .hits
            .iter()
            .find(|hit| hit.selected && hit.target == Target::Container(id))?;
        let container = self.containers().find(|c| c.id == id)?;
        let levels = SurfaceLevels::current(cx);
        let label = div()
            .absolute()
            .top_2()
            .left_2()
            .max_w_full()
            .rounded_md()
            .bg(levels.raised)
            .px_2()
            .py_1()
            .child(
                Label::new(self.container_label(container, cx))
                    .text_xs()
                    .truncate(),
            );
        let state = Presence::new(
            axlauncher_ui::ElementId::from(("structure-loot-arrival", id as usize)),
            true,
        )
        .transition(Transition::new(motion::ENTER_DURATION).easing(motion::DECELERATE_MID))
        .sample(window, cx);
        let scale = f32::from(self.preview.get().size.width) / WIDTH as f32;
        let [x, y] = hit.center.map(|value| px(value * scale));
        let radius = px(14. * scale + 22. * state.progress);
        let ring = div()
            .absolute()
            .left(x - radius)
            .top(y - radius)
            .size(radius * 2.)
            .rounded_full()
            .border_2()
            .border_color(rgb(0xffffff))
            .opacity(1. - state.progress);
        Some(
            div()
                .absolute()
                .inset_0()
                .when(self.hover.is_none(), |overlay| overlay.child(label))
                .when(state.progress < 1., |overlay| overlay.child(ring))
                .into_any_element(),
        )
    }
}
