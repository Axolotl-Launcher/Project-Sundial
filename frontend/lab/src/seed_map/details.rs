// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! A selected structure owns its request and view. Closing it drops late replies.

mod actions;
mod expanded;
mod frame;
mod interaction;
pub(super) mod labels;
mod landmarks;
mod loot;
pub(super) use loot::matches_item;
mod orientation;
mod parts;
mod projection;
mod rooms;
mod sections;
mod view;
use super::SeedMap;
use axlauncher_core::desktop::{
    data::DataRoot,
    seed_map::{Layout, Marker, Renderer, World},
};
use axlauncher_ui::{
    App, AppContext, Context, Entity, EventEmitter, InputState, Pixels, SliderState, Task, Window,
};
use projection::{Orbit, Preview};
use std::sync::Arc;

/// The original details panel's tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Tab {
    #[default]
    Overview,
    Layout,
    Loot,
}

enum Action {
    Focus(Option<usize>),
    Close,
    PreviewResized,
    Visited,
    Color(u32),
    Copy,
    Marker,
}

impl EventEmitter<Action> for Inspector {}

struct InspectorInputs {
    name: Entity<InputState>,
    version: &'static str,
    items: Entity<Arc<super::items::Items>>,
    state: Box<dyn Fn(&App) -> MarkerState>,
}

#[derive(Default)]
struct MarkerState {
    done: bool,
    drafting: bool,
    color: u32,
}

pub(super) struct Inspector {
    inputs: InspectorInputs,
    marker: Marker,
    /// Stable container ID for an inspector opened from a live area search.
    area_source: Option<u32>,
    /// Absent only in tests that never query the engine.
    source: Option<(DataRoot, World)>,
    tab: Tab,
    capabilities_open: bool,
    technical_open: bool,
    loot: loot::LootPanel,
    hover: Option<projection::PinHit>,
    layout: Option<Arc<Layout>>,
    filter: rooms::RoomFilter,
    part_order: Vec<usize>,
    part_scroll: axlauncher_ui::ListState,
    /// Width of the fitted preview when it occupies the entire map workspace.
    expanded_width: Option<Pixels>,
    compact: bool,
    error: Option<String>,
    orbit: Orbit,
    slice: Option<Entity<SliderState>>,
    drag: Option<interaction::Drag>,
    preview: std::rc::Rc<std::cell::Cell<axlauncher_ui::Bounds<Pixels>>>,
    frame: Option<Preview>,
    rendering: Option<Task<()>>,
}

impl SeedMap {
    /// Opens the structure inspector; the spawn point has no structure and uses the popup.
    pub(super) fn select_marker(
        &mut self,
        marker: Marker,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.selected_marker() == Some(marker) && self.details.is_some() {
            return;
        }
        self.open_inspector(marker, None, window, cx);
    }

    pub(super) fn open_inspector(
        &mut self,
        marker: Marker,
        area_source: Option<u32>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.clear_selection();
        self.pin = Some(marker.at);
        if marker.kind == axlauncher_core::desktop::seed_map::Feature::Spawn {
            self.pick = super::Pick::Spawn;
            return;
        }
        self.pick = super::Pick::Feature(marker);
        if area_source.is_none() {
            self.close_analysis();
        }
        let (Some(root), Some(world)) = (self.root.clone(), self.world) else {
            return;
        };
        if matches!(marker.kind, super::Feature::DataPack(_)) {
            return;
        }
        self.load_items(cx);
        let inputs = self.inspector_inputs(marker, cx);
        let panel = cx.new(|cx| Inspector::new(inputs, marker, area_source, root, world, cx));
        self.bind_inspector(panel, window, cx);
    }

    fn inspector_inputs(&self, marker: Marker, cx: &Context<'_, Self>) -> InspectorInputs {
        let owner = cx.weak_entity();
        let state = Box::new(move |cx: &App| {
            owner
                .upgrade()
                .map(|lab| lab.read(cx).marker_state(marker))
                .unwrap_or_default()
        });
        InspectorInputs {
            name: self.marker_name.clone(),
            version: self.version_label(cx).unwrap_or_default(),
            items: self.items.clone(),
            state,
        }
    }

    fn marker_state(&self, marker: Marker) -> MarkerState {
        MarkerState {
            done: self.is_completed(marker),
            drafting: self.drafting,
            color: self.marker_color,
        }
    }

    fn bind_inspector(
        &mut self,
        panel: Entity<Inspector>,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        cx.subscribe_in(&panel, window, Self::inspect_action)
            .detach();
        self.details = Some(panel);
    }

    fn inspect_action(
        &mut self,
        panel: &Entity<Inspector>,
        action: &Action,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.details.as_ref() != Some(panel) {
            return;
        }
        let marker = panel.read(cx).marker;
        match *action {
            Action::Focus(index) => self.part_focus = index,
            Action::Close => self.clear_selection(),
            Action::PreviewResized => window.focus(&self.focus, cx),
            Action::Visited => self.toggle_completed(marker, cx),
            Action::Color(color) => self.marker_color = color,
            Action::Copy => self.copy_teleport(marker.at, None, window, cx),
            Action::Marker if self.drafting => self.add_marker(marker.at, window, cx),
            Action::Marker => self.drafting = true,
        }
        cx.notify();
    }
}

impl SeedMap {
    pub(super) fn focused_part(&self) -> Option<usize> {
        self.part_focus
    }

    /// Selects a structure from its map layout and focuses the clicked piece.
    pub(super) fn select_piece(
        &mut self,
        marker: Marker,
        index: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.selected_marker() != Some(marker) || self.details.is_none() {
            self.select_marker(marker, window, cx);
        }
        self.part_focus = Some(index);
        if let Some(panel) = self.details.clone() {
            panel.update(cx, |panel, cx| panel.focus_quietly(Some(index), window, cx));
        }
        cx.notify();
    }
}

impl Inspector {
    fn new(
        inputs: InspectorInputs,
        marker: Marker,
        area_source: Option<u32>,
        root: DataRoot,
        world: World,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let (job_root, job_world) = (root.clone(), world);
        let job = cx.background_spawn(async move {
            Renderer::acquire(0)
                .map_err(|e| format!("{e:?}"))?
                .structure(&job_root, job_world, marker)
                .await
        });
        cx.spawn(async move |view, cx| {
            let result = job.await;
            view.update(cx, |panel, cx| panel.loaded(result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error,"Structure inspector closed"));
        })
        .detach();
        Self::pending(inputs, marker, area_source, Some((root, world)), cx)
    }

    fn pending(
        inputs: InspectorInputs,
        marker: Marker,
        area_source: Option<u32>,
        source: Option<(DataRoot, World)>,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        cx.on_release(|panel, cx| panel.discard_image(cx)).detach();
        Self {
            inputs,
            marker,
            area_source,
            source,
            tab: Tab::default(),
            capabilities_open: false,
            technical_open: false,
            loot: loot::LootPanel::default(),
            hover: None,
            layout: None,
            filter: rooms::RoomFilter::default(),
            part_order: Vec::new(),
            part_scroll: super::rows::state(),
            expanded_width: None,
            compact: false,
            error: None,
            orbit: Orbit::for_structure(marker.kind),
            slice: None,
            drag: None,
            preview: std::rc::Rc::default(),
            frame: None,
            rendering: None,
        }
    }

    fn loaded(&mut self, result: Result<Layout, String>, cx: &mut Context<'_, Self>) {
        match result {
            Ok(layout) => self.install_layout(layout, cx),
            Err(error) => self.error = Some(error),
        }
        let source = self.area_source;
        match source {
            Some(id) if self.align_container(id, cx) => self.tab = Tab::Layout,
            Some(_) => self.tab = Tab::Loot,
            None if self.tab == Tab::Loot => self.load_loot(cx),
            None => {}
        }
        self.redraw(cx);
    }

    fn set_focus(&mut self, index: Option<usize>, window: &mut Window, cx: &mut Context<'_, Self>) {
        cx.emit(Action::Focus(index));
        self.focus_quietly(index, window, cx);
    }

    /// Map selections already update the map, so only change the inspector here.
    fn focus_quietly(
        &mut self,
        index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if index.is_some_and(|id| !self.part_order.contains(&id)) {
            self.clear_filter();
        }
        self.reveal_part(index);
        self.orbit.focus = index;
        self.orbit.tracked = None;
        self.orbit.zoom = 1.;
        self.orbit.pan = [0.; 3];
        self.tab = Tab::Layout;
        self.reset_slice(window, cx);
        self.redraw(cx);
    }

    fn discard_image(&mut self, cx: &mut App) {
        if let Some(old) = self.frame.take() {
            cx.drop_image(old.image, None);
        }
    }

    fn redraw(&mut self, cx: &mut Context<'_, Self>) {
        self.hover = None;
        cx.notify();
        let Some(layout) = self.layout.clone() else {
            return;
        };
        if self.rendering.is_some() || layout.parts.is_empty() {
            return;
        }
        let orbit = self.orbit;
        let job = cx.background_spawn(async move { projection::render(&layout, orbit) });
        self.rendering = Some(cx.spawn(async move |view, cx| {
            let frame = job.await;
            view.update(cx, |panel, cx| panel.present(frame, cx))
                .unwrap_or_else(|error| tracing::debug!(%error,"Structure preview released"));
        }));
    }

    fn present(&mut self, frame: Preview, cx: &mut Context<'_, Self>) {
        self.discard_image(cx);
        let orbit = frame.orbit;
        self.frame = Some(frame);
        self.rendering = None;
        if self.orbit != orbit {
            self.redraw(cx);
        } else {
            cx.notify();
        }
    }

    fn reset_slice(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.orbit.cut = None;
        let Some(slider) = &self.slice else {
            return;
        };
        slider.update(cx, |state, cx| {
            state.set_value(state.max_value(), window, cx)
        });
    }

    pub(super) fn set_expanded(&mut self, expanded: bool, cx: &mut Context<'_, Self>) {
        if self.expanded_width.is_some() == expanded {
            return;
        }
        if self.drag.is_some() {
            self.end_drag(cx);
        }
        self.hover = None;
        self.expanded_width = expanded.then(|| self.preview.get().size.width);
        cx.emit(Action::PreviewResized);
        cx.notify();
    }

    fn set_tab(&mut self, tab: Tab, cx: &mut Context<'_, Self>) {
        self.tab = tab;
        if tab != Tab::Loot || !self.loot.loaded() {
            self.load_loot(cx);
        }
        cx.notify();
    }

    fn close(&self, cx: &mut Context<'_, Self>) {
        cx.emit(Action::Close);
    }
}

#[cfg(test)]
#[path = "../../../../tests/frontend/lab/src/seed_map/details.rs"]
mod tests;
