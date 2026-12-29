// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A larger viewport for the same frame, orbit, cut plane and selected piece.

use super::{Inspector, SeedMap, Tab, view::PREVIEW_ASPECT};
use crate::i18n::tr;
use axlauncher_core::desktop::seed_map::Layout;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, Context, DesignIcon, Entity, Pixels, Window, canvas, div, h_flex, px,
    square_icon_button, v_flex,
};

impl SeedMap {
    pub(in crate::seed_map) fn expanded_preview(&self, cx: &App) -> Option<Entity<Inspector>> {
        self.details
            .as_ref()
            .filter(|panel| panel.read(cx).expanded())
            .cloned()
    }
}

impl Inspector {
    fn expanded(&self) -> bool {
        self.expanded_width.is_some()
    }

    pub(super) fn resize_button(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let layout = self.layout.as_ref()?;
        if self.tab != Tab::Layout || !layout.insight.supported || layout.parts.is_empty() {
            return None;
        }
        let expanded = self.expanded();
        let (icon, label) = if expanded {
            (DesignIcon::Shrink, "seed-map.preview.restore")
        } else {
            (DesignIcon::Expand, "seed-map.preview.expand")
        };
        Some(
            square_icon_button("structure-expand", icon, tr(cx, label), false, cx)
                .on_click(cx.listener(move |this, _, _, cx| this.set_expanded(!expanded, cx)))
                .into_any_element(),
        )
    }

    pub(super) fn large_preview(
        &self,
        layout: &Layout,
        width: Pixels,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let controls = h_flex()
            .w_full()
            .flex_wrap()
            .justify_between()
            .gap_2()
            .child(self.modes(cx))
            .child(self.preview_toggles(layout, cx));
        let viewport = v_flex()
            .relative()
            .w_full()
            .flex_1()
            .min_h_0()
            .items_center()
            .justify_center()
            .child(fit_preview(width, cx.listener(Self::fit_width)))
            .child(div().w(width).max_w_full().child(self.preview(window, cx)));
        v_flex()
            .flex_1()
            .min_h_0()
            .gap_2()
            .child(controls)
            .child(viewport)
            .children(self.landmark_controls(layout, cx))
            .children(self.slice_controls(cx))
            .into_any_element()
    }

    fn fit_width(&mut self, width: &Pixels, _: &mut Window, cx: &mut Context<'_, Self>) {
        if self.expanded_width.is_some() && self.expanded_width != Some(*width) {
            self.expanded_width = Some(*width);
            cx.notify();
        }
    }
}

/// Measure the room left after the localized controls wrap. Only the
/// element changes size. The model stays at the user's current zoom.
fn fit_preview(
    width: Pixels,
    resize: impl FnOnce(&Pixels, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let available = bounds.size;
            let next = available
                .width
                .min(px(f32::from(available.height) * PREVIEW_ASPECT));
            if width != next {
                window.defer(cx, move |window, cx| resize(&next, window, cx));
            }
        },
        |_, (), _, _| {},
    )
    .absolute()
    .size_full()
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/lab/src/seed_map/details/expanded.rs"]
mod tests;
