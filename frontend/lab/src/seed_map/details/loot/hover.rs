// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Inspect a pin without losing the current selection or opening another tab.

use super::{Request, fetch};
use crate::i18n::tr;
use crate::seed_map::details::{
    Inspector, landmarks,
    projection::{PIN_BORDER, PinHit, Target, WIDTH},
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, AppContext, Context, Label, SurfaceLevels, div, h_flex, img, px, rgb,
    v_flex,
};
use axlauncher_ui::{Hsla, RenderImage};
use std::sync::Arc;

const ROWS: usize = 3;
const SLOTS_PER_ROW: usize = 9;
const CARD_WIDTH: f32 = 272.;
const INSET: f32 = 8.;
const SLOT: f32 = 26.;
const SLOT_ICON: f32 = 24.;
const COUNT_TEXT: f32 = 9.;
/// Extend the 11-pixel container square by two preview pixels on each side.
const HOVER_SIDE: f32 = 15.;

impl Inspector {
    pub(in crate::seed_map::details) fn hover_pin(
        &mut self,
        hit: Option<PinHit>,
        cx: &mut Context<'_, Self>,
    ) {
        let target = hit.map(|h| h.target);
        if target == self.hover.map(|h| h.target) {
            return;
        }
        self.hover = hit;
        self.loot.preview_job = None;
        if let Some(Target::Container(id)) = target {
            self.preview_loot(id, cx);
        }
        cx.notify();
    }

    fn preview_loot(&mut self, id: u32, cx: &mut Context<'_, Self>) {
        if self.loot.cache.contains_key(&id) {
            return;
        }
        let container = self
            .layout
            .as_ref()
            .and_then(|layout| layout.insight.containers().find(|c| c.id == id).cloned());
        let (Some(container), Some((root, world))) = (container, self.source.clone()) else {
            return;
        };
        let request = Request {
            root,
            world,
            marker: self.marker,
            missing: vec![container],
            cached: vec![(id, None)],
        };
        let job = cx.background_spawn(fetch(request));
        self.loot.preview_job = Some(cx.spawn(async move |view, cx| {
            let results = job.await;
            let update = view.update(cx, |panel, cx| panel.hover_loaded(results, cx));
            update.unwrap_or_else(|error| tracing::debug!(%error, "Structure inspector closed"));
        }));
    }

    fn hover_loaded(
        &mut self,
        results: Result<Vec<(u32, super::Loot)>, super::QueryError>,
        cx: &mut Context<'_, Self>,
    ) {
        match results {
            Ok(results) => self.loot.remember(&results),
            Err(error) => {
                tracing::debug!(error_kind = error.kind(), "Could not preview chest loot")
            }
        }
        cx.notify();
    }

    pub(in crate::seed_map::details) fn hover_card(
        &self,
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        let hover = self.hover?;
        let size = self.preview.get().size;
        let scale = f32::from(size.width) / WIDTH as f32;
        let [x, y] = hover.center.map(|value| value * scale);
        let width = (f32::from(size.width) - 2. * INSET).clamp(SLOT, CARD_WIDTH);
        let left = (x + 2. * INSET)
            .min(f32::from(size.width) - width - INSET)
            .max(INSET);
        let above = y > f32::from(size.height) / 2.;
        let content = match hover.target {
            Target::Container(id) => self.inventory_card(id, width, cx)?,
            Target::Landmark(id) => {
                let point = self.layout.as_ref()?.insight.markers().nth(id)?;
                landmarks::caption(point, cx)
            }
        };
        let surfaces = SurfaceLevels::current(cx);
        let card = v_flex()
            .debug_selector(|| "structure-pin-card".into())
            .absolute()
            .left(px(left))
            .when(above, |card| card.top(px(INSET)))
            .when(!above, |card| card.bottom(px(INSET)))
            .w(px(width))
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(surfaces.border)
            .bg(surfaces.raised)
            .shadow(surfaces.float_shadow(cx))
            .text_xs()
            .child(content);
        let side = HOVER_SIDE * scale;
        Some(
            div()
                .absolute()
                .inset_0()
                .when(matches!(hover.target, Target::Container(_)), |layer| {
                    layer.child(
                        div()
                            .debug_selector(|| "structure-hover-container".into())
                            .absolute()
                            .left(px(x - side / 2.))
                            .top(px(y - side / 2.))
                            .size(px(side))
                            .border(px(scale))
                            .border_color(rgb(PIN_BORDER))
                            .bg(rgb(hover.color)),
                    )
                })
                .child(card)
                .into_any_element(),
        )
    }

    fn inventory_card(&self, id: u32, width: f32, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let container = self
            .layout
            .as_ref()?
            .insight
            .containers()
            .find(|c| c.id == id)?;
        let label = Label::new(self.container_label(container, cx)).text_xs();
        let Some(loot) = self
            .loot
            .cache
            .get(&id)
            .filter(|l| l.supported && !l.items.is_empty())
        else {
            return Some(label.into_any_element());
        };
        let columns = (((width - 2. * INSET) / (SLOT + 2.)) as usize).clamp(1, SLOTS_PER_ROW);
        let shown = columns * ROWS;
        let fill = SurfaceLevels::current(cx).card;
        let items = self.items(cx);
        let slots = loot.items.iter().take(shown).enumerate();
        let slots = slots.map(|(index, item)| slot(index, item.count, items.icon(&item.id), fill));
        let grid = div()
            .grid()
            .grid_cols(columns as u16)
            .gap(px(2.))
            .children(slots.collect::<Vec<_>>());
        let muted = cx.theme().muted_foreground;
        let more = loot.items.len().saturating_sub(shown);
        let count = if more > 0 {
            tr(cx, "seed-map.preview.more-loot").replace("{count}", &more.to_string())
        } else {
            loot.items.len().to_string()
        };
        let title = if loot.estimated {
            tr(cx, "seed-map.area.estimated")
        } else {
            tr(cx, "seed-map.preview.chest-loot")
        };
        let summary = h_flex()
            .justify_between()
            .child(Label::new(title).text_xs())
            .child(Label::new(count).text_xs().text_color(muted));
        Some(
            v_flex()
                .gap_1()
                .child(label)
                .child(grid)
                .child(summary)
                .into_any_element(),
        )
    }
}

fn slot(index: usize, count: u32, icon: Option<Arc<RenderImage>>, fill: Hsla) -> AnyElement {
    let icon = icon.map(|icon| img(icon).size(px(SLOT_ICON)));
    let count = div()
        .absolute()
        .bottom_0()
        .right(px(1.))
        .text_size(px(COUNT_TEXT))
        .text_color(axlauncher_ui::white())
        .child(count.to_string());
    div()
        .id(("chest-slot", index))
        .relative()
        .size(px(SLOT))
        .flex()
        .items_center()
        .justify_center()
        .rounded_sm()
        .bg(fill)
        .children(icon)
        .child(count)
        .into_any_element()
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/lab/src/seed_map/details/loot/hover.rs"]
mod tests;
