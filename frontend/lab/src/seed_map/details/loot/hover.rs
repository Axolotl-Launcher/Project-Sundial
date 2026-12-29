// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Inspect a pin without losing the current selection or opening another tab.

use super::{Request, fetch};
use crate::i18n::tr;
use crate::seed_map::details::{
    Inspector, landmarks,
    projection::{HEIGHT, PIN_BORDER, PinHit, Target, WIDTH},
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, AppContext, AvailableSpace, Bounds, Context, Hsla, Label,
    PathBuilder, Pixels, Point, RenderImage, SurfaceLevels, Window, canvas, div, h_flex, img,
    kit::Size, point, px, relative, rgb, size, v_flex,
};
use std::sync::Arc;

const ROWS: usize = 3;
const SLOTS_PER_ROW: usize = 9;
const CARD_WIDTH: f32 = 272.;
const INSET: f32 = 8.;
/// Preferred gap in logical pixels from the hovered pin to its preview card.
const LEADER_LENGTH: f32 = 18.;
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
        let inspector = cx.entity();
        let build = move |width, compact, cx: &App| {
            inspector
                .read(cx)
                .pin_card(hover.target, width, compact, cx)
        };
        let callout = canvas(
            move |bounds, window, cx| Callout::layout(hover, bounds, build, window, cx),
            Callout::paint,
        )
        .absolute()
        .size_full();
        let [x, y] = hover.center.map(|v| v - HOVER_SIDE / 2.);
        Some(
            div()
                .absolute()
                .inset_0()
                .child(callout)
                .when(matches!(hover.target, Target::Container(_)), |layer| {
                    layer.child(
                        div()
                            .debug_selector(|| "structure-hover-container".into())
                            .absolute()
                            .left(relative(x / WIDTH as f32))
                            .top(relative(y / HEIGHT as f32))
                            .w(relative(HOVER_SIDE / WIDTH as f32))
                            .h(relative(HOVER_SIDE / HEIGHT as f32))
                            .border_1()
                            .border_color(rgb(PIN_BORDER))
                            .bg(rgb(hover.color)),
                    )
                })
                .into_any_element(),
        )
    }

    fn pin_card(
        &self,
        target: Target,
        width: Pixels,
        compact: bool,
        cx: &App,
    ) -> Option<AnyElement> {
        let content = match target {
            Target::Container(id) => self.inventory_card(id, width.into(), compact, cx)?,
            Target::Landmark(id) => {
                let point = self.layout.as_ref()?.insight.markers().nth(id)?;
                landmarks::caption(point, cx)
            }
        };
        let surfaces = SurfaceLevels::current(cx);
        Some(
            v_flex()
                .debug_selector(|| "structure-pin-card".into())
                .w(width)
                .p_2()
                .when(compact, |card| card.py_1())
                .rounded_md()
                .border_1()
                .border_color(surfaces.border)
                .bg(surfaces.raised)
                .shadow(surfaces.float_shadow(cx))
                .text_xs()
                .child(content)
                .into_any_element(),
        )
    }

    fn inventory_card(&self, id: u32, width: f32, compact: bool, cx: &App) -> Option<AnyElement> {
        let container = self
            .layout
            .as_ref()?
            .insight
            .containers()
            .find(|c| c.id == id)?;
        let label = Label::new(self.container_label(container, cx))
            .text_xs()
            .when(compact, |label| label.truncate());
        let Some(loot) = self
            .loot
            .cache
            .get(&id)
            .filter(|l| l.supported && !l.items.is_empty())
        else {
            return Some(label.into_any_element());
        };
        let columns = (((width - 2. * INSET) / (SLOT + 2.)) as usize).clamp(1, SLOTS_PER_ROW);
        let shown = if compact { columns } else { columns * ROWS };
        let fill = SurfaceLevels::current(cx).card;
        let items = self.items(cx);
        let slots = loot.items.iter().take(shown).enumerate();
        let slots =
            slots.map(|(index, item)| Callout::slot(index, item.count, items.icon(&item.id), fill));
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
                .when(!compact, |body| body.gap_1())
                .child(label)
                .child(grid)
                .child(summary)
                .into_any_element(),
        )
    }
}

struct Callout {
    card: AnyElement,
    line: [Point<Pixels>; 2],
    color: u32,
}

impl Callout {
    /// Measure the actual text and inventory again when an asynchronous loot result arrives.
    fn layout(
        hover: PinHit,
        preview: Bounds<Pixels>,
        build: impl Fn(Pixels, bool, &App) -> Option<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Self> {
        let visible = preview.intersect(&window.content_mask().bounds);
        let area = visible.inset(px(INSET));
        let scale = preview.size.width / WIDTH as f32;
        let [x, y] = hover.center;
        let pin = preview.origin + point(scale * x, preview.size.height * (y / HEIGHT as f32));
        if !visible.contains(&pin) || area.size.width < px(SLOT) {
            return None;
        }
        let width = area.size.width.min(px(CARD_WIDTH));
        let radius = hover.radius() as f32 + 0.5;
        let radius = match hover.target {
            Target::Container(_) => radius.max(HOVER_SIDE / 2.),
            Target::Landmark(_) => radius,
        };
        let gap = px(LEADER_LENGTH) + scale * radius;
        let side = (area.right() - pin.x).max(pin.x - area.left()) >= width + gap;
        let room = if side {
            area.size.height
        } else {
            (area.bottom() - pin.y).max(pin.y - area.top()) - gap
        };
        let available = size(AvailableSpace::Definite(width), AvailableSpace::MaxContent);
        let mut card = build(width, false, cx)?;
        let mut measured = card.layout_as_root(available, window, cx);
        if measured.height > room && matches!(hover.target, Target::Container(_)) {
            card = build(width, true, cx)?;
            measured = card.layout_as_root(available, window, cx);
        }
        let rect = card_bounds(area, pin, measured, gap, side);
        card.prepaint_at(rect.origin, window, cx);
        Some(Self {
            card,
            line: connector(hover, pin, scale * radius, rect),
            color: hover.color,
        })
    }

    fn paint(_: Bounds<Pixels>, callout: Option<Self>, window: &mut Window, cx: &mut App) {
        let Some(mut callout) = callout else { return };
        callout.stroke(window, px(3.), PIN_BORDER);
        callout.stroke(window, px(1.5), callout.color);
        callout.card.paint(window, cx);
    }

    fn stroke(&self, window: &mut Window, width: Pixels, color: u32) {
        let [pin, end] = self.line;
        let mut path = PathBuilder::stroke(width);
        path.move_to(pin);
        path.line_to(end);
        if let Ok(line) = path.build() {
            window.paint_path(line, rgb(color));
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
}

fn card_bounds(
    area: Bounds<Pixels>,
    pin: Point<Pixels>,
    card: Size<Pixels>,
    gap: Pixels,
    side: bool,
) -> Bounds<Pixels> {
    let adjacent = |at: Pixels, mid: Pixels, extent: Pixels| {
        if at <= mid {
            at + gap
        } else {
            at - gap - extent
        }
    };
    let origin = if side {
        point(
            adjacent(pin.x, area.center().x, card.width),
            pin.y - card.height / 2.,
        )
    } else {
        point(
            pin.x - card.width / 2.,
            adjacent(pin.y, area.center().y, card.height),
        )
    };
    let last = point(area.right() - card.width, area.bottom() - card.height);
    Bounds::new(origin.clamp(&area.origin, &last.max(&area.origin)), card)
}

/// Start at the outline and tuck the far end under the card, clear of its rounded corners.
fn connector(
    hover: PinHit,
    pin: Point<Pixels>,
    radius: Pixels,
    card: Bounds<Pixels>,
) -> [Point<Pixels>; 2] {
    let inset = card.inset(px(INSET));
    let end = pin.clamp(&inset.origin, &inset.bottom_right());
    let delta = end - pin;
    let extent = hover.extent(delta.x.into(), delta.y.into());
    let edge = pin + delta * (f32::from(radius) / extent.max(1.)).min(1.);
    [edge, end]
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/lab/src/seed_map/details/loot/hover.rs"]
mod tests;
