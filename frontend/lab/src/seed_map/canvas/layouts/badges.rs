// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Place labels against actual footprints. An icon beats obscuring the next room.

use super::{Marker, SeedMap};
use crate::seed_map::features;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Bounds, COMPACT_INLINE_GAP as GAP, COMPACT_TEXT, Context, Label,
    Pixels, SharedString, SurfaceLevels, Window, div, img, point, px, quiet_tooltip, size,
};

const SIDE: Pixels = px(32.);
const NAME_SPAN: Pixels = px(122.);

type Rect = Bounds<Pixels>;

struct Site {
    marker: Marker,
    rect: Rect,
    projected: bool,
    selected: bool,
}

fn place(target: Rect, width: Pixels, area: Rect, occupied: &[Rect]) -> Option<Rect> {
    let limit = area.bottom_right();
    if width > area.size.width || SIDE > area.size.height {
        return None;
    }
    let center = target.center();
    let edge = target.bottom_right();
    let x = (center.x - width / 2.).clamp(area.origin.x, limit.x - width);
    let y = (center.y - SIDE / 2.).clamp(area.origin.y, limit.y - SIDE);
    [
        point(x, target.origin.y - SIDE - GAP),
        point(x, edge.y + GAP),
        point(edge.x + GAP, y),
        point(target.origin.x - width - GAP, y),
    ]
    .into_iter()
    .map(|at| Rect::new(at, size(width, SIDE)))
    .find(|rect| {
        let end = rect.bottom_right();
        rect.origin.x >= area.origin.x
            && rect.origin.y >= area.origin.y
            && end.x <= limit.x
            && end.y <= limit.y
            && !occupied
                .iter()
                .any(|b| b.intersects(&rect.dilate(GAP / 2.)))
    })
}

fn label_width(title: &'static str, window: &Window) -> Pixels {
    let mut run = window.text_style().to_run(title.len());
    run.font.weight = axlauncher_ui::FontWeight::SEMIBOLD;
    let text = window
        .text_system()
        .shape_line(title.into(), COMPACT_TEXT, &[run], None);
    (text.width + px(48.)).min(px(220.))
}

impl SeedMap {
    pub(in crate::seed_map) fn annotation_area(&self) -> Rect {
        let bounds = self.camera.bounds;
        let top = if self.short_map() {
            px(66.)
        } else {
            axlauncher_ui::COMPACT_BUTTON_HEIGHT
        };
        let side = if self.short_map() { px(12.) } else { px(64.) };
        let bottom = if self.show_bottom_bar() {
            px(78.)
        } else {
            px(12.)
        };
        Rect::new(
            bounds.origin + point(side, top),
            size(
                bounds.size.width - side * 2.,
                bounds.size.height - top - bottom,
            ),
        )
    }

    fn badge_sites(&self) -> Vec<Site> {
        let mut sites = self
            .layouts
            .order
            .iter()
            .copied()
            .filter_map(|marker| {
                let layout = self.layouts.ready(marker);
                let projected = layout.filter(|layout| self.show_footprint(marker, layout));
                let rect = projected.map_or_else(
                    || Rect::centered_at(self.camera.screen(marker.at), size(px(42.), px(42.))),
                    |layout| layout.screen(self.camera),
                );
                rect.intersects(&self.camera.bounds).then_some(Site {
                    marker,
                    rect,
                    projected: projected.is_some(),
                    selected: self.selected_marker() == Some(marker),
                })
            })
            .collect::<Vec<_>>();
        // Prioritize the selection without changing the order of equally important labels on pan.
        sites.sort_unstable_by_key(|site| (!site.selected, !site.projected, site.marker));
        sites
    }

    pub(in crate::seed_map) fn structure_badges(
        &self,
        window: &Window,
        cx: &Context<'_, Self>,
    ) -> Vec<AnyElement> {
        if !self.layouts_visible() {
            return Vec::new();
        }
        let sites = self.badge_sites();
        let mut occupied = sites.iter().map(|s| s.rect).collect::<Vec<_>>();
        if let Some(at) = self.pin {
            occupied.push(Rect::centered_at(
                self.camera.screen(at),
                size(px(26.), px(26.)),
            ));
        }
        let area = self.annotation_area();
        sites
            .into_iter()
            .filter(|s| s.projected || self.chrome.names)
            .filter_map(|site| {
                let label = features::marker_title(site.marker, cx);
                let named = site.selected || self.chrome.names || site.rect.size.width >= NAME_SPAN;
                let title = named.then(|| label_width(label, window));
                let try_width = |width| place(site.rect, width, area, &occupied);
                let full = title.and_then(try_width);
                let icon = || site.projected.then(|| try_width(SIDE)).flatten();
                let rect = full.or_else(icon)?;
                occupied.push(rect);
                let title = self.layouts.titles.get(&site.marker)?;
                Some(self.badge(&site, rect, label, title.clone(), cx))
            })
            .collect()
    }

    fn badge(
        &self,
        site: &Site,
        rect: Rect,
        label: &'static str,
        title: SharedString,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let surfaces = SurfaceLevels::current(cx);
        let marker = site.marker;
        let [x, z] = marker.at;
        let origin = rect.origin - self.camera.bounds.origin;
        let id = (u64::from(x as u32) << 32) | u64::from(z as u32);
        let icon = self
            .icons
            .get(marker)
            .map(|icon| img(icon).size(px(22.)).flex_shrink_0());
        let compact = rect.size.width == SIDE;
        div()
            .id((label, id))
            .aria_label(title.clone())
            .absolute()
            .left(origin.x)
            .top(origin.y)
            .w(rect.size.width)
            .h(SIDE)
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .border_1()
            .border_color(surfaces.border)
            .bg(surfaces.overlay)
            .shadow_sm()
            .text_size(COMPACT_TEXT)
            .font_weight(axlauncher_ui::FontWeight::SEMIBOLD)
            .cursor_pointer()
            .hover(|b| b.bg(surfaces.raised))
            .tooltip(move |w, cx| quiet_tooltip(title.clone(), w, cx))
            .when(site.selected, |b| {
                b.border_2().border_color(cx.theme().primary)
            })
            .occlude()
            .on_click(cx.listener(move |this, _, window, cx| {
                window.focus(&this.focus, cx);
                this.select_marker(marker, window, cx);
                cx.notify();
            }))
            .children(icon)
            .when(!compact, |b| {
                b.gap_1p5().px_1p5().child(Label::new(label).truncate())
            })
            .into_any_element()
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/lab/src/seed_map/canvas/layouts/badges.rs"]
mod tests;
