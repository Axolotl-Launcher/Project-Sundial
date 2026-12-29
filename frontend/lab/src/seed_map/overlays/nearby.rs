// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Structure lookup from a fixed map center, including starts beyond the viewport.

use super::{Chrome, Feature, LANES, Marker, Mode, SeedMap, features};
use crate::picker::{OptionLabel, Picker};
use axlauncher_core::desktop::{
    data::DataRoot,
    seed_map::{
        Renderer, World,
        discovery::{NEARBY_RADII, NearbySearch},
    },
};
use axlauncher_ui::{
    App, AppContext, AsyncApp, Context, SelectEvent, SelectState, Task, WeakEntity, Window,
};

#[path = "nearby/bearing.rs"]
mod bearing;
#[path = "nearby/view.rs"]
mod view;

#[derive(Default)]
pub(super) struct Nearby {
    pub(super) open: bool,
    choices: Vec<Feature>,
    picker: Option<Picker<Feature>>,
    kind: Option<Feature>,
    radius: Option<usize>,
    origin: [i32; 2],
    hits: Vec<Marker>,
    preview: Option<Marker>,
    progress: Option<(usize, usize)>,
    failed: bool,
    generation: u64,
    task: Option<Task<()>>,
}

impl Chrome {
    pub(super) fn dismiss_panels(&mut self) {
        self.settings_open = false;
        self.layers_open = false;
        self.nearby.close();
    }
}

impl Nearby {
    fn radius_index(&self) -> usize {
        self.radius.unwrap_or(1)
    }

    pub(super) fn close(&mut self) {
        self.open = false;
        self.cancel();
    }

    fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.task = None;
        self.preview = None;
    }

    fn hover(&mut self, generation: u64, marker: Marker, over: bool) -> bool {
        if !self.open || self.generation != generation {
            return false;
        }
        if over && self.hits.contains(&marker) && self.preview != Some(marker) {
            self.preview = Some(marker);
            return true;
        }
        if !over && self.preview == Some(marker) {
            self.preview = None;
            return true;
        }
        false
    }

    fn update(&mut self, generation: u64, query: &NearbySearch, failed: bool) -> bool {
        if !self.open || self.generation != generation {
            return false;
        }
        self.failed = failed;
        self.hits = query.hits().to_vec();
        self.preview = self.preview.filter(|m| self.hits.contains(m));
        self.progress = (!failed && query.next_region().is_some()).then(|| query.progress());
        true
    }

    pub(super) fn refresh_labels(&self, window: &mut Window, cx: &mut App) {
        let Some(picker) = &self.picker else { return };
        picker.update(cx, |state, cx| {
            state.set_items(options(&self.choices, cx), window, cx)
        });
    }
}

fn options(kinds: &[Feature], cx: &App) -> Vec<OptionLabel<Feature>> {
    kinds
        .iter()
        .map(|&k| OptionLabel::new(k, features::label(k, cx)))
        .collect()
}

impl SeedMap {
    pub(super) fn nearby_choices(&self, cx: &App) -> Vec<Feature> {
        features::choices(self.dimension)
            .iter()
            .copied()
            .filter(|&k| features::searchable(k) && self.feature_supported(k, cx))
            .collect()
    }

    pub(super) fn toggle_nearby(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.chrome.nearby.open {
            self.chrome.nearby.close();
            window.focus(&self.focus, cx);
            cx.notify();
        } else {
            self.open_nearby(None, window, cx);
        }
    }

    pub(super) fn open_nearby(
        &mut self,
        requested: Option<Feature>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.world.is_none() || self.underground_mode() || self.error.is_some() {
            return;
        }
        let choices = self.nearby_choices(cx);
        let preferred = requested.or(self.chrome.nearby.kind);
        let Some(kind) = preferred
            .filter(|k| choices.contains(k))
            .or_else(|| choices.iter().copied().find(|&k| self.layers.contains(k)))
            .or_else(|| choices.first().copied())
        else {
            return;
        };
        self.stop_camera(window, cx);
        self.chrome.dismiss_panels();
        self.stop_measuring();
        self.chrome.nearby.open = true;
        self.chrome.nearby.origin = self.camera.center.map(|v| v.floor() as i32);
        self.install_nearby_picker(choices, kind, window, cx);
        self.find_nearby(cx);
        window.focus(&self.focus, cx);
    }

    fn install_nearby_picker(
        &mut self,
        choices: Vec<Feature>,
        kind: Feature,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let picker = cx.new(|cx| {
            let mut picker = SelectState::new(options(&choices, cx), None, window, cx)
                .searchable(choices.len() > 6);
            picker.set_selected_value(&kind, window, cx);
            picker
        });
        cx.subscribe(&picker, Self::nearby_confirmed).detach();
        let state = &mut self.chrome.nearby;
        state.kind = Some(kind);
        state.picker = Some(picker);
        state.choices = choices;
    }

    fn nearby_confirmed(
        &mut self,
        picker: Picker<Feature>,
        event: &SelectEvent<Vec<OptionLabel<Feature>>>,
        cx: &mut Context<'_, Self>,
    ) {
        let state = &mut self.chrome.nearby;
        if !state.open || state.picker.as_ref() != Some(&picker) {
            return;
        }
        if let SelectEvent::Confirm(Some(kind)) = event
            && state.kind != Some(*kind)
        {
            state.kind = Some(*kind);
            self.find_nearby(cx);
        }
    }

    /// A version profile can arrive after the first request.
    pub(super) fn sync_nearby(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.chrome.nearby.open {
            return;
        }
        let choices = self.nearby_choices(cx);
        if choices == self.chrome.nearby.choices {
            return;
        }
        let previous = self.chrome.nearby.kind;
        let Some(kind) = previous
            .filter(|k| choices.contains(k))
            .or_else(|| choices.first().copied())
        else {
            self.chrome.nearby.close();
            return;
        };
        self.install_nearby_picker(choices, kind, window, cx);
        if previous != Some(kind) {
            self.find_nearby(cx);
        }
    }

    fn find_nearby(&mut self, cx: &mut Context<'_, Self>) {
        let state = &mut self.chrome.nearby;
        state.cancel();
        state.hits.clear();
        state.progress = None;
        state.failed = false;
        cx.notify();
        let (Some(root), Some(world), Some(kind)) = (self.root.clone(), self.world, state.kind)
        else {
            state.failed = true;
            return;
        };
        let radius = NEARBY_RADII[state.radius_index()];
        let query = NearbySearch::new(kind, state.origin, radius);
        state.progress = Some(query.progress());
        let generation = state.generation;
        state.task = Some(cx.spawn(async move |view, cx| {
            scan(query, root, world, kind, generation, view, cx).await;
        }));
    }

    pub(super) fn visit_structure(
        &mut self,
        marker: Marker,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(world) = self.world else { return };
        self.remember_jump(self.dimension, marker.at);
        self.chrome.dismiss_panels();
        self.set_mode(Mode::Structures, window, cx);
        self.stop_measuring();
        if !self.layers.contains(marker.kind) {
            self.layers.set(marker.kind, true);
            self.apply_world(
                world.with_layers(features::visible(self.layers, self.dimension)),
                cx,
            );
        }
        self.center_on(marker.at, window, cx);
        self.select_marker(marker, window, cx);
        window.focus(&self.focus, cx);
        cx.notify();
    }
}

/// Yield between worker requests so closing or replacing the query stops the scan.
async fn scan(
    mut query: NearbySearch,
    root: DataRoot,
    world: World,
    kind: Feature,
    generation: u64,
    view: WeakEntity<SeedMap>,
    cx: &mut AsyncApp,
) {
    let mut shown = 0;
    while let Some(region) = query.next_region() {
        let data = root.clone();
        let bounds = query.bounds();
        let result = cx
            .background_spawn(async move {
                Renderer::acquire(LANES - 1)?
                    .structures_in(&data, world, region, bounds, &[kind])
                    .await
            })
            .await;
        let failed = result.is_err();
        match result {
            Ok(markers) => query.accept(&markers),
            Err(error) => tracing::warn!(?error, "Nearby structure query failed"),
        }
        let (done, total) = query.progress();
        let complete = failed || query.next_region().is_none();
        if !complete && shown == query.hits().len() && !done.is_multiple_of((total / 20).max(1)) {
            continue;
        }
        shown = query.hits().len();
        let active = view.update(cx, |map, cx| {
            cx.notify();
            map.chrome.nearby.update(generation, &query, failed)
        });
        if !active.unwrap_or(false) || complete {
            return;
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/lab/src/seed_map/overlays/nearby.rs"]
mod tests;
