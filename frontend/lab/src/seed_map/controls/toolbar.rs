// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The configuration card: edition, version, seed tools, dimension, coordinates and depth.

use super::{SeedMap, pickers::dimension_label};
use crate::i18n::tr;
use axlauncher_core::desktop::seed_map::Dimension;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DesignIcon, Div, IconName, IntoElement, Label,
    SurfaceLevels, compact_select, div, h_flex, primary_button, px, quiet_tooltip, relative,
    secondary_button, square_icon_button, text_input, v_flex,
};

/// The original grid splits the first row 0.8 : 0.45 : 1.75.
const EDITION_SHARE: f32 = 0.8 / 3.;
const VERSION_SHARE: f32 = 0.45 / 3.;
const DIMENSIONS: [Dimension; 3] = [Dimension::Overworld, Dimension::Nether, Dimension::End];
/// Dimensions the selected release cannot generate stay visible but inert.
const UNSUPPORTED_OPACITY: f32 = 0.45;
const ROW_HEIGHT: f32 = 36.;
const LABELS_WIDTH: f32 = 840.;
const DIMENSION_LABELS_WIDTH: f32 = 698.;

fn group(label: &'static str, control: impl IntoElement, cx: &App) -> Div {
    titled_group(label, tr(cx, label), control, cx)
}

fn titled_group(
    id: &'static str,
    title: impl Into<axlauncher_ui::SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> Div {
    v_flex()
        .min_w_0()
        .gap(px(5.))
        .child(
            Label::new(title)
                .id(id)
                .truncate()
                .text_xs()
                .font_weight(axlauncher_ui::FontWeight::BOLD)
                .text_color(cx.theme().muted_foreground),
        )
        .child(
            v_flex()
                .h(px(ROW_HEIGHT))
                .w_full()
                .justify_center()
                .child(control),
        )
}

fn axis_prefix(axis: &'static str, cx: &App) -> impl IntoElement + use<> {
    Label::new(axis)
        .id(axis)
        .text_xs()
        .font_weight(axlauncher_ui::FontWeight::EXTRA_BOLD)
        .text_color(cx.theme().muted_foreground)
}

impl SeedMap {
    pub(super) fn configuration(&self, cx: &Context<'_, Self>) -> AnyElement {
        let surfaces = SurfaceLevels::current(cx);
        v_flex()
            .flex_shrink_0()
            .gap_2()
            .py_2()
            .px_3()
            .rounded_md()
            .border_1()
            .border_color(surfaces.border)
            .bg(surfaces.card)
            .child(self.primary_row(cx))
            .child(self.secondary_row(cx))
            .into_any_element()
    }

    fn primary_row(&self, cx: &Context<'_, Self>) -> AnyElement {
        let edition = compact_select(&self.edition, false, cx)
            .id("map-edition")
            .accessibility_label(tr(cx, "seed-map.edition"))
            .w_full();
        let version = compact_select(&self.version, false, cx)
            .id("map-version")
            .accessibility_label(tr(cx, "seed-map.version"))
            .w_full();
        h_flex()
            .w_full()
            .gap_3()
            .items_end()
            .child(
                group("seed-map.edition", edition, cx)
                    .w(relative(EDITION_SHARE))
                    .min_w(px(108.)),
            )
            .child(
                group("seed-map.version", version, cx)
                    .w(relative(VERSION_SHARE))
                    .min_w(px(96.)),
            )
            .child(
                group("seed-map.seed", self.seed_row(cx), cx)
                    .flex_1()
                    .min_w_0(),
            )
            .into_any_element()
    }

    fn seed_row(&self, cx: &Context<'_, Self>) -> AnyElement {
        let input = text_input(&self.seed, false, cx)
            .id("map-seed")
            .aria_label(tr(cx, "seed-map.seed"))
            .prefix(
                axlauncher_ui::Icon::new(DesignIcon::Hash).text_color(cx.theme().muted_foreground),
            )
            .w_full();
        let random = square_icon_button(
            "map-random-seed",
            IconName::RefreshCw,
            tr(cx, "seed-map.random-seed"),
            false,
            cx,
        )
        .on_click(cx.listener(|this, _, window, cx| this.randomize_seed(window, cx)));
        let label = tr(cx, "seed-map.import-from-instance");
        let import = if self.split.width() < LABELS_WIDTH {
            square_icon_button("map-import-world", DesignIcon::Download, label, false, cx)
        } else {
            secondary_button("map-import-world", false, cx)
                .icon(DesignIcon::Download)
                .label(label)
        }
        .on_click(cx.listener(|this, _, window, cx| {
            this.import(super::data_packs::Input::World, window, cx)
        }));
        h_flex()
            .w_full()
            .gap_2()
            .child(div().flex_1().min_w_0().child(input))
            .child(random)
            .child(self.history_menu(cx))
            .child(import)
            .into_any_element()
    }

    fn dimension_switch(&self, cx: &Context<'_, Self>) -> AnyElement {
        let surfaces = SurfaceLevels::current(cx);
        let mut row = h_flex()
            .h(px(ROW_HEIGHT))
            .flex_shrink_0()
            .rounded_md()
            .border_1()
            .border_color(surfaces.border)
            .bg(surfaces.raised)
            .overflow_hidden();
        for (index, dimension) in DIMENSIONS.into_iter().enumerate() {
            row = row.child(self.dimension_option(index, dimension, cx));
        }
        row.into_any_element()
    }

    fn dimension_option(
        &self,
        index: usize,
        dimension: Dimension,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let surfaces = SurfaceLevels::current(cx);
        let selected = dimension == self.dimension;
        let supported = self.dimension_supported(dimension, cx);
        let icon_only = self.split.width() < DIMENSION_LABELS_WIDTH;
        let label = dimension_label(dimension, cx);
        let icon = [DesignIcon::Globe, DesignIcon::Flame, DesignIcon::Orbit][index];
        let pick = cx.listener(move |this, _: &axlauncher_ui::ClickEvent, window, cx| {
            this.select_dimension(dimension, window, cx)
        });
        let (fill, ink) = if selected {
            (cx.theme().primary, cx.theme().primary_foreground)
        } else {
            (surfaces.raised, cx.theme().foreground)
        };
        div()
            .id(("map-dimension", index))
            .aria_label(label)
            .h_full()
            .when(icon_only, |b| {
                b.w(px(36.))
                    .tooltip(move |w, cx| quiet_tooltip(label, w, cx))
            })
            .when(!icon_only, |b| b.min_w(px(72.)).px_2())
            .flex()
            .items_center()
            .justify_center()
            .text_sm()
            .font_weight(axlauncher_ui::FontWeight::SEMIBOLD)
            .bg(fill)
            .text_color(ink)
            .when(!supported, |option| option.opacity(UNSUPPORTED_OPACITY))
            .when(supported && !selected, |option| {
                option
                    .cursor_pointer()
                    .hover(|o| o.bg(surfaces.overlay))
                    .on_click(pick)
            })
            .when(icon_only, |b| {
                b.child(axlauncher_ui::Icon::new(icon).size_4())
            })
            .when(!icon_only, |b| b.child(label))
            .into_any_element()
    }

    fn coordinate_row(&self, cx: &Context<'_, Self>) -> AnyElement {
        let [east, south] = &self.coordinates;
        let field = |state, axis: &'static str, id: &'static str| {
            div()
                .id(id)
                .flex_1()
                .min_w_0()
                .tooltip(|w, cx| quiet_tooltip(tr(cx, "seed-map.coordinate-hint"), w, cx))
                .child(
                    text_input(state, false, cx)
                        .id(axis)
                        .aria_label(axis)
                        .prefix(axis_prefix(axis, cx))
                        .h(px(ROW_HEIGHT))
                        .w_full(),
                )
        };
        let label = tr(cx, "seed-map.go");
        let go = if self.split.width() < 630. {
            square_icon_button("map-go", DesignIcon::Compass, label, true, cx)
        } else {
            primary_button("map-go", false, cx)
                .icon(DesignIcon::Compass)
                .label(label)
        }
        .h(px(ROW_HEIGHT))
        .on_click(cx.listener(|this, _, window, cx| this.go_to_coordinates(window, cx)));
        h_flex()
            .w_full()
            .gap_2()
            .child(field(east, "X", "map-axis-x"))
            .child(field(south, "Z", "map-axis-z"))
            .child(go)
            .into_any_element()
    }

    fn secondary_row(&self, cx: &Context<'_, Self>) -> AnyElement {
        let mut title = tr(cx, "seed-map.coordinates").to_owned();
        if let Some(dimension) = self.destination.filter(|d| *d != self.dimension) {
            title = format!("{title} · {}", dimension_label(dimension, cx));
        }
        let depth_width = if self.split.width() < LABELS_WIDTH {
            146.
        } else {
            168.
        };
        let depth = compact_select(&self.depth, false, cx)
            .id("map-depth")
            .accessibility_label(tr(cx, "seed-map.depth"))
            .w_full();
        h_flex()
            .w_full()
            .gap_3()
            .items_end()
            .child(group("seed-map.dimension", self.dimension_switch(cx), cx).flex_shrink_0())
            .child(
                titled_group("seed-map.coordinates", title, self.coordinate_row(cx), cx)
                    .flex_1()
                    .min_w_0(),
            )
            .when(
                self.dimension == Dimension::Overworld && !self.underground_mode(),
                |row| {
                    row.child(
                        group("seed-map.depth", depth, cx)
                            .w(px(depth_width))
                            .flex_shrink_0(),
                    )
                },
            )
            .into_any_element()
    }
}
