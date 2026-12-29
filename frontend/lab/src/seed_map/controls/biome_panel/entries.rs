// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Biome picker rows for vanilla artwork and namespaced data pack IDs.

use super::{Biome, SeedMap};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, CheckboxState, Context, FontWeight, Label, Window, div, h_flex, img, px,
    quiet_checkbox, quiet_row_checkbox, quiet_tooltip, rgb, v_flex,
};

impl SeedMap {
    pub(super) fn biome_grid(
        &self,
        members: &[Biome],
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let mut grid = div().grid().grid_cols(2).gap(px(7.)).px_2().pb_2();
        for &biome in members {
            grid = grid.child(self.biome_option(biome, window, cx));
        }
        grid.into_any_element()
    }

    fn biome_option(
        &self,
        biome: Biome,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let state = if self.highlight.selected.contains(&biome.id) {
            CheckboxState::Checked
        } else {
            CheckboxState::Unchecked
        };
        let pick = cx.listener(move |this, _: &(), window, cx| {
            this.pick_biome(biome.id, biome.category.dimension(), window, cx)
        });
        let art = self.icons.biome(biome.id);
        h_flex()
            .id(("map-biome-option", usize::from(biome.id)))
            .gap_2()
            .min_w_0()
            .child(
                div()
                    .size(px(22.))
                    .flex_shrink_0()
                    .rounded_sm()
                    .border_1()
                    .border_color(rgb(biome.color))
                    .when_some(art, |frame, art| {
                        frame.child(img(art).size_full().rounded_sm())
                    }),
            )
            .child(
                quiet_checkbox(
                    ("map-biome", usize::from(biome.id)),
                    tr(cx, biome.key),
                    state,
                    false,
                    window,
                    cx,
                )
                .on_change(move |_, _, window, cx| pick(&(), window, cx)),
            )
            .into_any_element()
    }

    pub(super) fn pack_biome_list(
        &self,
        query: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        let packs = self.packs.active.as_ref()?;
        let mut entries = packs
            .placed_biomes()
            .filter(|b| b.name.contains(query))
            .peekable();
        entries.peek()?;
        let mut group = v_flex().gap_2().px_2().pb_2().child(
            Label::new(tr(cx, "seed-map.pack.title"))
                .text_sm()
                .font_weight(FontWeight::BOLD),
        );
        for biome in entries {
            let id = biome.id;
            group = group.child(self.pack_biome_option(
                id,
                biome.color,
                biome.name.clone(),
                window,
                cx,
            ));
        }
        Some(group.into_any_element())
    }

    fn pack_biome_option(
        &self,
        id: u8,
        color: u32,
        text: String,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let state = if self.highlight.selected.contains(&id) {
            CheckboxState::Checked
        } else {
            CheckboxState::Unchecked
        };
        let pick = cx.listener(move |map, _: &(), window, cx| {
            map.pick_biome(id, map.dimension, window, cx);
        });
        let swatch = div()
            .size(px(16.))
            .rounded_sm()
            .bg(rgb(color))
            .flex_shrink_0();
        let item = quiet_row_checkbox(
            ("map-pack-biome", usize::from(id)),
            text.clone(),
            state,
            false,
            window,
            cx,
        )
        .child(
            h_flex()
                .gap_2()
                .min_w_0()
                .child(swatch)
                .child(Label::new(text.clone()).truncate()),
        )
        .on_change(move |_, _, window, cx| pick(&(), window, cx));
        div()
            .id(("map-pack-row", usize::from(id)))
            .child(item)
            .tooltip(move |window, cx| quiet_tooltip(text.clone(), window, cx))
            .into_any_element()
    }
}
