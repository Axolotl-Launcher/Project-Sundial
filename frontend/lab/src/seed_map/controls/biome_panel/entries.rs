// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Resolve the dimension for a selection and show extra biomes by registry ID.

use super::{super::Dimension, SeedMap};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, Context, FontWeight, Label, Window, div, h_flex, px, quiet_row_checkbox,
    quiet_tooltip, rgb, v_flex,
};

impl SeedMap {
    pub(super) fn pick_biome(
        &mut self,
        id: u8,
        home: Dimension,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let added = self.highlight.selected.insert(id);
        if !added {
            self.highlight.selected.remove(&id);
        }
        self.highlight.enabled = !self.highlight.selected.is_empty();
        let home = self
            .packs
            .active
            .as_ref()
            .and_then(|p| p.home(id, self.dimension))
            .unwrap_or(home);
        if added && home != self.dimension {
            self.select_dimension(home, window, cx);
        }
        self.apply_tint(cx);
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
        let state = self.highlight.checkbox(id);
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
