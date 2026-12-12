// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The inspector's action row: copy /tp, add a marker and mark the structure visited.

use super::Inspector;
use crate::i18n::tr;
use crate::panel::lab::Lab;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, CheckboxState, Context, DesignIcon, Window, div, h_flex,
    primary_button, quiet_checkbox, rgb, secondary_button, text_input, v_flex,
};

impl Inspector {
    /// Copy /tp, add a marker with a name and color, and the visited checkbox.
    pub(super) fn actions(&self, window: &mut Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let marker = self.marker;
        let lab = self.owner.upgrade();
        let done = lab
            .as_ref()
            .is_some_and(|lab| lab.read(cx).is_completed(marker, cx));
        let drafting = lab.as_ref().is_some_and(|lab| lab.read(cx).drafting);
        let state = if done {
            CheckboxState::Checked
        } else {
            CheckboxState::Unchecked
        };
        let toggle = cx.listener(move |this, _: &(), window, cx| {
            this.with_lab(window, cx, |lab, _, cx| lab.toggle_completed(marker, cx));
            cx.notify();
        });
        let visited = quiet_checkbox(
            "structure-visited",
            tr(cx, "seed-map.visited"),
            state,
            false,
            window,
            cx,
        )
        .on_change(move |_, _, window, cx| toggle(&(), window, cx));
        let teleport = secondary_button("structure-teleport", false, cx)
            .icon(DesignIcon::ClipboardCopy)
            .label(tr(cx, "seed-map.copy-teleport"))
            .on_click(cx.listener(|this, _, window, cx| this.copy_teleport(window, cx)));
        let add = if drafting {
            primary_button("structure-add-marker", false, cx)
        } else {
            secondary_button("structure-add-marker", false, cx)
        }
        .icon(DesignIcon::Pin)
        .label(tr(cx, "seed-map.add-marker"))
        .on_click(cx.listener(move |this, _, window, cx| this.add_marker(drafting, window, cx)));
        let draft = lab.filter(|_| drafting).map(|lab| self.draft(&lab, cx));
        v_flex()
            .gap_2()
            .children(draft)
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .items_center()
                    .child(teleport)
                    .child(add)
                    .child(visited),
            )
            .into_any_element()
    }

    fn draft(
        &self,
        lab: &axlauncher_ui::Entity<crate::panel::lab::Lab>,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let lab = lab.read(cx);
        let swatches = crate::panel::lab::journal::MARKER_COLORS
            .map(|color| self.swatch(color, lab.marker_color == color, cx));
        v_flex()
            .gap_2()
            .child(
                text_input(&lab.marker_name, false, cx)
                    .id("structure-marker-name")
                    .w_full(),
            )
            .child(h_flex().gap_1p5().children(swatches))
            .into_any_element()
    }

    fn swatch(&self, color: u32, chosen: bool, cx: &Context<'_, Self>) -> AnyElement {
        let ring = cx.theme().foreground;
        div()
            .id(("structure-marker-color", color as usize))
            .size_6()
            .rounded_full()
            .cursor_pointer()
            .bg(rgb(color))
            .when(chosen, |dot| dot.border_2().border_color(ring))
            .on_click(cx.listener(move |this, _, window, cx| this.pick_color(color, window, cx)))
            .into_any_element()
    }

    fn pick_color(&mut self, color: u32, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.with_lab(window, cx, |lab, _, cx| set_color(lab, color, cx));
        cx.notify();
    }

    fn copy_teleport(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let at = self.marker.at;
        self.with_lab(window, cx, |lab, window, cx| {
            lab.copy_teleport(at, None, window, cx)
        });
    }

    fn add_marker(&mut self, drafting: bool, window: &mut Window, cx: &mut Context<'_, Self>) {
        let at = self.marker.at;
        self.with_lab(window, cx, |lab, window, cx| {
            draft_or_add(lab, drafting, at, window, cx)
        });
        cx.notify();
    }
}

fn set_color(lab: &mut Lab, color: u32, cx: &mut Context<'_, Lab>) {
    lab.marker_color = color;
    cx.notify();
}

/// The first press opens the draft; the second saves the marker.
fn draft_or_add(
    lab: &mut Lab,
    drafting: bool,
    at: [i32; 2],
    window: &mut Window,
    cx: &mut Context<'_, Lab>,
) {
    if drafting {
        lab.add_marker(at, window, cx);
        return;
    }
    lab.drafting = true;
    cx.notify();
}
