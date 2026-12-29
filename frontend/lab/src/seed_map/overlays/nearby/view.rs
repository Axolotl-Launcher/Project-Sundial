// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Radius and structure controls stay in reach above the nearest confirmed starts.

use super::{Marker, NEARBY_RADII, Nearby, SeedMap, WIDTH, bearing::Bearing};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, COMPACT_BUTTON_HEIGHT, Context, DesignIcon, FontWeight, Icon,
    IconName, Label, ProgressState, QuietTabs, SharedString, Window, compact_select, div, h_flex,
    motion, px, quiet_progress, secondary_button, skeleton_block, square_icon_button, v_flex,
};

pub(in crate::seed_map) struct Row {
    marker: Marker,
    heading: Bearing,
    at: SharedString,
    bearing: SharedString,
    description: SharedString,
}

impl Row {
    fn new(origin: [i32; 2], marker: Marker, cx: &App) -> Self {
        let [x, z] = marker.at;
        let at = format!("X {x}   Z {z}");
        let heading = Bearing::between(origin, marker);
        let direction = tr(cx, heading.label);
        let dx = f64::from(x - origin[0]);
        let dz = f64::from(z - origin[1]);
        let blocks = format!("{:.0}", dx.hypot(dz));
        let distance = tr(cx, "seed-map.distance").replace("{distance}", &blocks);
        Self {
            marker,
            heading,
            description: format!("{at}, {direction}, {distance}").into(),
            at: at.into(),
            // The radius heading names the unit. Leave room for signed
            // world-border coordinates and the completed checkmark.
            bearing: format!("{direction} · {blocks}").into(),
        }
    }
}

impl Nearby {
    fn result_rows(&self, cx: &App) -> &[Row] {
        self.rows.get_or_init(|| {
            self.hits
                .iter()
                .map(|&m| Row::new(self.origin, m, cx))
                .collect()
        })
    }
}

impl SeedMap {
    fn nearby_heading(&self, cx: &Context<'_, Self>) -> AnyElement {
        let [x, z] = self.chrome.nearby.origin;
        let refresh = square_icon_button(
            "map-nearby-here",
            IconName::RefreshCw,
            tr(cx, "seed-map.nearby.here"),
            false,
            cx,
        )
        .on_click(cx.listener(|this, _, window, cx| {
            this.stop_camera(window, cx);
            this.chrome.nearby.origin = this.camera.center.map(|v| v.floor() as i32);
            this.find_nearby(cx);
            window.focus(&this.focus, cx);
        }));
        let close = square_icon_button(
            "map-nearby-close",
            IconName::Close,
            tr(cx, "seed-map.close-panel"),
            false,
            cx,
        )
        .on_click(cx.listener(|this, _, window, cx| this.toggle_nearby(window, cx)));
        h_flex()
            .w_full()
            .gap_1()
            .child(
                Label::new(tr(cx, "seed-map.search-nearby"))
                    .text_sm()
                    .font_weight(FontWeight::BOLD),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .text_right()
                    .truncate()
                    .child(format!("X {x}   Z {z}")),
            )
            .child(refresh)
            .child(close)
            .into_any_element()
    }

    fn radius_tabs(&self, cx: &Context<'_, Self>) -> AnyElement {
        let mut tabs = QuietTabs::segmented("map-nearby-radius")
            .selected_index(self.chrome.nearby.radius_index());
        for radius in NEARBY_RADII {
            tabs = tabs.tab(None, radius.to_string());
        }
        h_flex()
            .w_full()
            .justify_between()
            .child(
                Label::new(tr(cx, "seed-map.nearby.radius"))
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            )
            .child(tabs.on_change(cx.listener(Self::select_radius)))
            .into_any_element()
    }

    fn select_radius(&mut self, index: &usize, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.chrome.nearby.radius_index() != *index {
            self.chrome.nearby.radius = Some(*index);
            self.find_nearby(cx);
        }
        window.focus(&self.focus, cx);
    }

    fn nearby_row(&self, row: &Row, i: usize, cx: &Context<'_, Self>) -> AnyElement {
        let marker = row.marker;
        let generation = self.chrome.nearby.generation;
        let jump = secondary_button(("map-nearby-result", i), false, cx)
            .accessibility_label(row.description.clone())
            .flex_1()
            .min_w_0()
            .h(COMPACT_BUTTON_HEIGHT)
            .px_2()
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .text_xs()
                    .child(row.heading.compass(cx))
                    .child(Label::new(row.at.clone()).flex_shrink_0())
                    .when(self.is_completed(marker), |row| {
                        row.child(Icon::new(IconName::Check).size_3())
                    })
                    .child(
                        Label::new(row.bearing.clone())
                            .ml_auto()
                            .flex_shrink_0()
                            .text_color(cx.theme().muted_foreground),
                    ),
            )
            .on_click(
                cx.listener(move |this, _, window, cx| this.visit_structure(marker, window, cx)),
            );
        let copy = square_icon_button(
            ("map-nearby-copy", i),
            DesignIcon::ClipboardCopy,
            tr(cx, "seed-map.copy-teleport"),
            false,
            cx,
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            this.copy_teleport(marker.at, None, window, cx);
        }));
        h_flex()
            .id(("map-nearby-row", i))
            .w_full()
            .flex_shrink_0()
            .gap_1()
            .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                this.preview_structure(generation, marker, *over, cx);
            }))
            .child(jump)
            .child(copy)
            .into_any_element()
    }

    fn preview_structure(
        &mut self,
        generation: u64,
        marker: Marker,
        over: bool,
        cx: &mut Context<'_, Self>,
    ) {
        if self.chrome.nearby.hover(generation, marker, over) {
            cx.notify();
        }
    }

    fn nearby_rows(&self, cx: &Context<'_, Self>) -> AnyElement {
        let state = &self.chrome.nearby;
        let rows = state
            .result_rows(cx)
            .iter()
            .enumerate()
            .map(|(i, m)| self.nearby_row(m, i, cx));
        let message = if let Some(error) = state.error {
            Some(match error {
                super::QueryError::Unavailable => "seed-map.nearby.failed",
                other => crate::seed_map::query_message(other),
            })
        } else if state.hits.is_empty() {
            Some("seed-map.nearby.empty")
        } else {
            None
        };
        v_flex()
            .gap_1()
            .w_full()
            .children(rows)
            .when_some(message, |list, key| {
                list.child(
                    div()
                        .py_3()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr(cx, key)),
                )
            })
            .into_any_element()
    }

    fn nearby_results(&self, window: &mut Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let state = &self.chrome.nearby;
        let ready = !state.hits.is_empty() || state.progress.is_none();
        let rows = ready.then(|| self.nearby_rows(cx));
        motion::loading_swap("map-nearby-results", rows, window, cx, |cx| {
            v_flex()
                .gap_1()
                .w_full()
                .children((0..3).map(|_| skeleton_block(cx).w_full().h(COMPACT_BUTTON_HEIGHT)))
                .into_any_element()
        })
    }

    pub(in crate::seed_map) fn nearby_panel(
        &self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        let state = &self.chrome.nearby;
        let progress = motion::surface_progress("map-find", state.open, window, cx)?;
        let picker = compact_select(state.picker.as_ref()?, !state.open, cx)
            .id("map-nearby-type")
            .accessibility_label(tr(cx, "seed-map.mode.structures"))
            .w_full();
        let (panel, height, bottom) = self.map_flyout(WIDTH, progress, cx);
        let header = v_flex()
            .flex_shrink_0()
            .gap_1()
            .w_full()
            .child(self.nearby_heading(cx))
            .child(picker)
            .child(self.radius_tabs(cx));
        let results = v_flex()
            .gap_1()
            .w_full()
            .child(self.nearby_results(window, cx))
            .when_some(state.progress, |list, (done, total)| {
                let label = tr(cx, "seed-map.nearby.searching");
                list.child(quiet_progress(
                    "map-nearby-progress",
                    label,
                    ProgressState::Determinate(done as f32 * 100. / total.max(1) as f32),
                    cx,
                ))
                .child(
                    Label::new(format!("{label}  {done} / {total}"))
                        .text_xs()
                        .text_color(cx.theme().muted_foreground),
                )
            });
        // Anchor the header so new results grow down without moving earlier buttons.
        let panel = panel
            .top(self.camera.bounds.size.height - bottom - height)
            .right(px(self.nearby_side()))
            .flex()
            .flex_col()
            .gap_1();
        let id = ("map-nearby-rows", state.generation as usize);
        let panel = if height < px(240.) {
            Self::scroll_flyout(panel.child(header).child(results.flex_shrink_0()), id)
        } else {
            panel
                .id("map-nearby-panel")
                .child(header)
                .child(Self::scroll_flyout(results.min_h_0().p_1(), id))
        };
        Some(
            panel
                .when(!state.open, |panel| {
                    panel.child(div().absolute().inset_0().occlude())
                })
                .into_any_element(),
        )
    }
}
