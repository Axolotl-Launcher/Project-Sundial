// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The map display mode and the strip's mode switch.

use super::{
    Mode, SeedMap,
    underground::{Exit, Fly, FrameChanged},
};
use crate::i18n::tr;
use axlauncher_core::desktop::seed_map::Dimension;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, AppContext, Context, DesignIcon, Sizable, SurfaceLevels, Window, div,
    h_flex, kit::component::spinner::Spinner, px, quiet_tooltip,
};

const MODES: [(Mode, DesignIcon, &str); 3] = [
    (
        Mode::Structures,
        DesignIcon::Landmark,
        "seed-map.mode.structures",
    ),
    (Mode::Ores, DesignIcon::Pickaxe, "seed-map.mode.ores"),
    (
        Mode::Underground,
        DesignIcon::Layers,
        "seed-map.underground-mode",
    ),
];
/// Unavailable modes stay visible but inert.
const DISABLED_OPACITY: f32 = 0.5;

impl SeedMap {
    fn mode_available(&self, mode: Mode, cx: &axlauncher_ui::App) -> bool {
        match mode {
            Mode::Structures => true,
            Mode::Ores => self.ores_supported(),
            Mode::Underground => self.underground_layers(cx) != 0,
        }
    }

    pub(super) fn set_mode(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<'_, Self>) {
        if mode == self.mode || !self.mode_available(mode, cx) {
            return;
        }
        if mode == Mode::Ores && self.dimension == Dimension::End {
            self.select_dimension(Dimension::Overworld, window, cx);
        }
        if mode == Mode::Ores {
            self.load_items(cx);
        }
        if mode != Mode::Underground {
            self.surface_mode = mode;
        }
        self.stop_camera(window, cx);
        self.drag = None;
        if let Some(fly) = &self.underground {
            fly.update(cx, |fly, cx| fly.travel(mode == Mode::Underground, cx));
        }
        self.mode = mode;
        self.stop_measuring();
        self.close_analysis();
        self.clear_selection();
        self.chrome.layers_open = false;
        self.chrome.settings_open = false;
        self.ensure_ore_selection(cx);
        self.refresh(cx);
    }

    /// Leaves a mode that the selected release or dimension no longer supports.
    pub(super) fn fit_mode(&mut self, cx: &axlauncher_ui::App) {
        if !self.mode_available(self.surface_mode, cx) {
            self.surface_mode = Mode::Structures;
        }
        if !self.mode_available(self.mode, cx) {
            self.mode = Mode::Structures;
            self.surface_mode = Mode::Structures;
        }
    }

    pub(super) fn underground_mode(&self) -> bool {
        self.mode == Mode::Underground
    }

    pub(super) fn heading_key(&self) -> &'static str {
        match self.mode {
            Mode::Structures => "seed-map.layers",
            Mode::Ores => "seed-map.ore-layers",
            Mode::Underground => "seed-map.underground-mode",
        }
    }

    pub(super) fn mode_switch(&self, cx: &Context<'_, Self>) -> AnyElement {
        let surfaces = SurfaceLevels::current(cx);
        let mut row = h_flex()
            .gap(px(3.))
            .p(px(3.))
            .rounded_sm()
            .border_1()
            .border_color(surfaces.border)
            .bg(surfaces.card);
        for (index, &(mode, icon, key)) in MODES.iter().enumerate() {
            row = row.child(self.mode_button(index, mode, icon, key, cx));
        }
        row.into_any_element()
    }

    fn mode_button(
        &self,
        index: usize,
        mode: Mode,
        icon: DesignIcon,
        key: &'static str,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let surfaces = SurfaceLevels::current(cx);
        let active = self.mode == mode;
        let available = self.mode_available(mode, cx);
        let compact = self.split.width() < 640. && !active;
        let label = tr(cx, key);
        let pending = active
            && mode == Mode::Underground
            && self
                .underground
                .as_ref()
                .is_some_and(|fly| fly.read(cx).awaiting_frame());
        let button = h_flex()
            .id(("map-mode", index))
            .aria_label(label)
            .h_7()
            .px_2()
            .gap_1()
            .rounded_sm()
            .text_xs()
            .font_weight(axlauncher_ui::FontWeight::SEMIBOLD)
            .child(axlauncher_ui::Icon::new(icon).size_3p5())
            .when(!compact, |button| button.child(label))
            .when(pending, |button| {
                button.child(
                    div()
                        .id("underground-loading")
                        .debug_selector(|| "underground-loading".into())
                        .flex_shrink_0()
                        .size_3()
                        .child(
                            Spinner::new()
                                .with_size(px(12.))
                                .color(cx.theme().primary_foreground),
                        ),
                )
            });
        let button = if active {
            button
                .bg(cx.theme().primary)
                .text_color(cx.theme().primary_foreground)
        } else if available {
            button
                .cursor_pointer()
                .hover(|b| b.bg(surfaces.raised))
                .on_click(cx.listener(move |this, _, window, cx| this.set_mode(mode, window, cx)))
        } else {
            button.opacity(DISABLED_OPACITY)
        };
        let blocked = !available && mode == Mode::Ores;
        let hint = if blocked {
            tr(cx, "seed-map.ores-require-modern")
        } else {
            label
        };
        div()
            .child(button.when(blocked || compact, |button| {
                button.tooltip(move |window, cx| quiet_tooltip(hint, window, cx))
            }))
            .into_any_element()
    }
}

impl SeedMap {
    /// Keeps one fly view for the current world while underground mode is shown.
    pub(super) fn sync_underground(
        &mut self,
        window: &axlauncher_ui::Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some((root, world)) = self.root.clone().zip(self.world) else {
            self.underground = None;
            return;
        };
        if self.underground.as_ref().is_some_and(|fly| {
            let fly = fly.read(cx);
            fly.same_world(world) && (self.underground_mode() || fly.returning(cx))
        }) {
            return;
        }
        self.underground = None;
        if !self.underground_mode() {
            return;
        }
        self.mount_underground(root, world, window, cx);
    }

    fn mount_underground(
        &mut self,
        root: super::DataRoot,
        world: super::World,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        let center = self.camera.center;
        let fly = cx.new(|cx| Fly::new(root, world, center, cx));
        cx.subscribe(&fly, |_, _, _: &FrameChanged, cx| cx.notify())
            .detach();
        cx.subscribe_in(&fly, window, |lab, _, _: &Exit, window, cx| {
            lab.set_mode(lab.surface_mode, window, cx)
        })
        .detach();
        self.underground = Some(fly);
    }
}
