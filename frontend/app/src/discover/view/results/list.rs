// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::kit::component::Colorize;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Div, ElementId, IntoElement, ListRowKind, Pixels, Stateful,
    SurfaceLevels, div, h_flex, list_row, px, relative, v_flex,
};

const LIST_RADIUS: Pixels = px(14.);
const STATS_WIDTH: Pixels = px(284.);
const STATS_MIN_WIDTH: Pixels = px(200.);
const CATEGORY_WIDTH: Pixels = px(96.);

pub(in crate::discover::view) fn catalog_row(
    id: impl Into<ElementId>,
    (index, count): (usize, usize),
    selected: bool,
    cx: &App,
) -> Stateful<Div> {
    let card = SurfaceLevels::current(cx).card;
    list_row(id, ListRowKind::Resource, index, selected, cx)
        .when(!selected, |row| {
            row.bg(if index.is_multiple_of(2) {
                card
            } else {
                cx.theme().foreground.mix_oklab(card, 0.065)
            })
        })
        .when(index == 0, |row| row.rounded_t(LIST_RADIUS))
        .when(index + 1 == count, |row| row.rounded_b(LIST_RADIUS))
}

pub(in crate::discover::view) fn category_chip(
    id: ElementId,
    label: String,
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    h_flex()
        .id(id)
        .min_w_0()
        .max_w_full()
        .h(px(23.))
        .px(px(9.))
        .rounded_full()
        .bg(theme.foreground.opacity(0.085))
        .text_color(theme.foreground.opacity(0.84))
        .text_size(px(12.))
        .child(div().min_w_0().truncate().child(label))
}

pub(in crate::discover::view) fn list_viewport(
    content: impl IntoElement,
    inset: Pixels,
    cx: &App,
) -> Div {
    use axlauncher_ui::{PathBuilder, canvas, point};
    let background = axlauncher_ui::DiscoverColors::current(cx).background;
    let corners = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let radius = LIST_RADIUS
                .min(bounds.size.height / 2.)
                .min(bounds.size.width / 2.);
            if radius <= px(0.) {
                return;
            }
            let mut path = PathBuilder::fill();
            for (x, y, dx, dy) in [
                (bounds.left(), bounds.top(), radius, radius),
                (bounds.right(), bounds.top(), -radius, radius),
                (bounds.left(), bounds.bottom(), radius, -radius),
                (bounds.right(), bounds.bottom(), -radius, -radius),
            ] {
                path.move_to(point(x, y));
                path.line_to(point(x + dx, y));
                path.cubic_bezier_to(
                    point(x, y + dy),
                    point(x + dx * 0.447715, y),
                    point(x, y + dy * 0.447715),
                );
                path.close();
            }
            match path.build() {
                Ok(path) => window.paint_path(path, background),
                Err(error) => tracing::debug!(%error, "Could not paint catalog corners"),
            }
        },
    )
    .size_full();
    v_flex()
        .relative()
        .flex_1()
        .min_h_0()
        .w_full()
        .child(content)
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(inset)
                .right(inset)
                .debug_selector(|| "catalog-fixed-corners".into())
                .child(corners),
        )
}

pub(in crate::discover::view) fn list_surface(rows: Vec<AnyElement>, cx: &App) -> AnyElement {
    v_flex()
        .w_full()
        .rounded(LIST_RADIUS)
        .shadow(axlauncher_ui::panel_shadow(cx))
        .children(rows)
        .into_any_element()
}

pub(in crate::discover::view) fn category_column() -> Div {
    h_flex()
        .justify_center()
        .w(relative(0.08))
        .max_w(CATEGORY_WIDTH)
        .flex_shrink_0()
}

pub(in crate::discover::view) fn stats_column() -> Div {
    h_flex()
        .w(relative(0.25))
        .min_w(STATS_MIN_WIDTH)
        .max_w(STATS_WIDTH)
        .flex_shrink_0()
}
