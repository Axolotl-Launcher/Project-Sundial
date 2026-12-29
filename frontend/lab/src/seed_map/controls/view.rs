// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Page frame: header, configuration card, error banner and the map experience.

use super::{SeedMap, pickers::dimension_label};
use crate::i18n::tr;
use axlauncher_core::desktop::seed_map::InvalidSlice;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, IconName, IntoElement, Label, Render, SurfaceLevels,
    TagKind, Window, code_tag, div, h_flex, open_quiet_dialog, px, secondary_button,
    square_icon_button, tag, v_flex,
};

/// Formats blocks per pixel the way the original scale badge does.
pub(super) fn scale_text(scale: f64) -> String {
    if scale >= 10. {
        return format!("{}", scale.round());
    }
    let text = format!("{scale:.2}");
    text.strip_suffix(".00").map_or(text.clone(), str::to_owned)
}

impl SeedMap {
    fn header(&self, cx: &Context<'_, Self>) -> AnyElement {
        let version = self
            .version
            .read(cx)
            .selected_value()
            .copied()
            .unwrap_or_default();
        let edition = if self.large_biomes(cx) {
            tr(cx, "seed-map.edition.java-large-biomes")
        } else {
            tr(cx, "seed-map.edition.java")
        };
        let dimension = dimension_label(self.dimension, cx);
        let scale = tr(cx, "seed-map.map-scale").replace("{scale}", &scale_text(self.camera.scale));
        let badge = tag("map-scale", TagKind::Neutral, scale, cx);
        let info = square_icon_button(
            "map-copyright",
            IconName::Info,
            tr(cx, "seed-map.copyright.open"),
            false,
            cx,
        )
        .on_click(|_, window, cx| open_copyright(window, cx));
        h_flex()
            .min_h_9()
            .flex_shrink_0()
            .justify_between()
            .gap_3()
            .child(
                v_flex()
                    .min_w_0()
                    .child(
                        Label::new(tr(cx, "seed-map.title"))
                            .text_xl()
                            .font_weight(axlauncher_ui::FontWeight::BOLD),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_1()
                            .child(
                                Label::new(edition)
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground),
                            )
                            .child(code_tag("seed-map-version", version, cx))
                            .child(
                                Label::new(format!("· {dimension}"))
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .min_w_0()
                    .gap_2()
                    .children(self.cursor_readout(cx))
                    .children(self.visit_controls(cx))
                    .child(badge)
                    .child(info),
            )
            .into_any_element()
    }

    fn error_banner(&self, error: &InvalidSlice, cx: &Context<'_, Self>) -> AnyElement {
        let danger = cx.theme().danger;
        let retry = secondary_button("map-retry", false, cx)
            .icon(IconName::RefreshCw)
            .label(tr(cx, "seed-map.retry-map"))
            .on_click(cx.listener(|this, _, _, cx| this.generate(cx)));
        v_flex()
            .flex_shrink_0()
            .gap_2()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(danger)
            .bg(danger.opacity(0.14))
            .child(
                h_flex()
                    .gap_2()
                    .child(axlauncher_ui::Icon::new(IconName::CircleX).text_color(danger))
                    .child(
                        Label::new(tr(cx, "seed-map.map-failed"))
                            .font_weight(axlauncher_ui::FontWeight::BOLD),
                    ),
            )
            .child(Label::new(error_message(error, cx)).text_sm())
            .child(h_flex().child(retry))
            .into_any_element()
    }

    fn side_panel(&self) -> Option<AnyElement> {
        // Opening a result temporarily covers the live analysis, preserving its scroll anchor.
        let inspector = self.details.clone().map(IntoElement::into_any_element);
        inspector.or_else(|| self.area.panel.clone().map(IntoElement::into_any_element))
    }

    fn experience(&self, window: &mut Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let surfaces = SurfaceLevels::current(cx);
        let narrow = self.split.narrow();
        let basis = self.map_basis();
        let map = div()
            .id("seed-map-shell")
            .relative()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .when(basis.is_none(), |map| map.flex_1().size_full())
            .when_some(basis.filter(|_| !narrow), |map, basis| {
                map.flex_none().h_full().w(basis)
            })
            .when_some(basis.filter(|_| narrow), |map, basis| {
                map.flex_none().w_full().h(basis)
            })
            .bg(surfaces.card);
        let map = if let Some(fly) = &self.underground {
            let depth = fly.read(cx).depth();
            map.child(fly.clone())
                .children(self.surface_plane(depth, window, cx))
        } else {
            self.map_controls(map.child(self.stage(cx)), window, cx)
        };
        self.split_view(map, narrow, window, cx)
    }

    fn map_controls(
        &self,
        map: axlauncher_ui::Stateful<axlauncher_ui::Div>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> axlauncher_ui::Stateful<axlauncher_ui::Div> {
        map.children(self.chunk_labels())
            .when(!self.chrome.measuring, |map| {
                map.children(self.structure_badges(window, cx))
            })
            .children(self.custom_pins(cx))
            .children(self.coordinate_rulers(cx))
            .children(self.selection_ring(window, cx))
            .children(self.selection_mark())
            .children(self.nearby_guide(window, cx))
            .when(!self.chrome.nearby.open || !self.narrow_search(), |map| {
                map.child(self.zoom_stack(cx)).child(self.tool_stack(cx))
            })
            .children(self.status_chips(cx))
            .when(self.show_bottom_bar(), |map| {
                map.child(self.bottom_toolbar(window, cx))
            })
            .children(self.selection_popup(window, cx))
            .children(self.settings_panel(window, cx))
            .children(self.nearby_panel(window, cx))
    }

    fn surface_plane(
        &self,
        depth: super::underground::Depth,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        if depth.surface_opacity() <= 0. {
            return None;
        }
        let ground = cx.entity();
        let plane = axlauncher_ui::canvas(
            |_, _, _| {},
            move |bounds, (), window, cx| {
                let lab = ground.read(cx);
                let mut camera = lab.camera;
                camera.bounds = bounds;
                camera.scale /= depth.magnification();
                lab.paint_ground(camera, depth.surface_opacity() == 1., window, cx);
            },
        )
        .absolute()
        .size_full();
        let mut layer = div()
            .absolute()
            .inset_0()
            .opacity(depth.surface_opacity())
            .child(plane);
        if depth.labels() > 0. {
            layer = layer.child(self.surface_labels(depth, window, cx));
        }
        Some(
            layer
                .child(div().absolute().inset_0().occlude())
                .into_any_element(),
        )
    }

    fn surface_labels(
        &self,
        depth: super::underground::Depth,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let view = cx.entity();
        let marks = axlauncher_ui::canvas(
            |_, _, _| {},
            move |_, (), window, cx| view.read(cx).paint_marks(window),
        )
        .absolute()
        .size_full();
        let labels = div()
            .id("surface-labels")
            .absolute()
            .inset_0()
            .opacity(depth.labels())
            .child(marks);
        self.map_controls(labels, window, cx).into_any_element()
    }

    fn split_view(
        &self,
        map: axlauncher_ui::Stateful<axlauncher_ui::Div>,
        narrow: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let surfaces = SurfaceLevels::current(cx);
        v_flex()
            .flex_1()
            .min_h_0()
            .rounded_md()
            .child(self.layer_strip(window, cx))
            .child(
                div()
                    .id("seed-map-split")
                    .relative()
                    .flex()
                    .when(narrow, |split| split.flex_col())
                    .flex_1()
                    .min_h_0()
                    .rounded_b_md()
                    .border_x_1()
                    .border_b_1()
                    .border_color(surfaces.border)
                    .overflow_hidden()
                    .on_mouse_move(cx.listener(Self::split_drag))
                    .child(self.split_probe())
                    .child(map)
                    .children(self.divider(cx))
                    .children(self.side_panel()),
            )
            .into_any_element()
    }
}

impl Render for SeedMap {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.animate_camera(window, cx);
        self.sync_nearby(window, cx);
        let expanded = self.chrome.expanded;
        let surfaces = SurfaceLevels::current(cx);
        if self.mode == super::Mode::Ores {
            self.sync_range_sliders(window, cx);
        }
        self.sync_underground(window, cx);
        let page = v_flex()
            .id("seed-map-page")
            .on_key_down(cx.listener(Self::dismiss_key))
            .size_full()
            .min_h_0()
            .when(expanded, |page| page.p_3())
            .when(!expanded, |page| page.p_4())
            .gap_3()
            .bg(surfaces.floor);
        if let Some(inspector) = self.expanded_preview(cx) {
            return page.track_focus(&self.focus).child(inspector);
        }
        page.when(!expanded, |page| {
            page.child(self.header(cx)).child(self.configuration(cx))
        })
        .when_some(self.notice.clone(), |page, notice| {
            let warning = cx.theme().warning;
            page.child(
                h_flex()
                    .gap_2()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(warning.opacity(0.35))
                    .bg(warning.opacity(0.1))
                    .child(axlauncher_ui::Icon::new(IconName::Info).text_color(warning))
                    .child(
                        Label::new(notice)
                            .min_w_0()
                            .text_sm()
                            .text_color(cx.theme().foreground),
                    ),
            )
        })
        .when_some(self.error.as_ref().filter(|_| !expanded), |page, error| {
            page.child(self.error_banner(error, cx))
        })
        .child(self.experience(window, cx))
    }
}

fn open_copyright(window: &mut Window, cx: &mut App) {
    open_quiet_dialog(window, cx, |dialog, _, cx| {
        let section = |heading: &'static str, body: &'static str| {
            v_flex()
                .gap_1()
                .child(
                    Label::new(tr(cx, heading))
                        .id(heading)
                        .font_weight(axlauncher_ui::FontWeight::BOLD),
                )
                .child(
                    Label::new(tr(cx, body))
                        .id(body)
                        .text_sm()
                        .text_color(cx.theme().muted_foreground),
                )
        };
        dialog.title(tr(cx, "seed-map.copyright.title")).child(
            v_flex()
                .gap_4()
                .child(section(
                    "seed-map.copyright.engine-heading",
                    "seed-map.copyright.engine-body",
                ))
                .child(section(
                    "seed-map.copyright.icons-heading",
                    "seed-map.copyright.icons-body",
                ))
                .child(section(
                    "seed-map.copyright.disclaimer-heading",
                    "seed-map.copyright.disclaimer-body",
                )),
        )
    });
}

fn error_message(error: &InvalidSlice, cx: &App) -> String {
    match error {
        InvalidSlice::Coordinates => tr(cx, "seed-map.range").into(),
        InvalidSlice::Version => tr(cx, "seed-map.version-unavailable").into(),
        InvalidSlice::Engine(reason) => format!("{}: {reason}", tr(cx, "seed-map.failed")),
        InvalidSlice::Seed => tr(cx, "seed-map.invalid").into(),
    }
}
