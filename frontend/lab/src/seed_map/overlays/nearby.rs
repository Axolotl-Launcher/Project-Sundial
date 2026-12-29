// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Structure lookup from a fixed map center, including starts beyond the viewport.

use super::{Feature, LANES, Marker, Mode, SeedMap, features, panels::Nearby};
use crate::picker::{OptionLabel, Picker};
use axlauncher_core::desktop::{
    data::DataRoot,
    seed_map::{
        InvalidSlice, Region, Renderer, World,
        discovery::{NEARBY_RADII, NearbySearch, Rect},
    },
};
use axlauncher_ui::{
    App, AppContext, AsyncApp, Context, SelectEvent, SelectState, WeakEntity, Window, px,
};

#[path = "nearby/bearing.rs"]
mod bearing;
#[path = "nearby/view.rs"]
mod view;

const WIDTH: f32 = 364.;

impl SeedMap {
    pub(in crate::seed_map) fn narrow_search(&self) -> bool {
        let controls = if self.short_map() { 300. } else { 150. };
        self.camera.bounds.size.width < px(WIDTH + controls)
    }

    fn nearby_side(&self) -> f32 {
        if self.narrow_search() {
            12.
        } else if self.short_map() {
            146.
        } else {
            68.
        }
    }

    fn nearby_inset(&self) -> f32 {
        WIDTH + self.nearby_side()
    }

    pub(super) fn nearby_choices(&self, cx: &App) -> Vec<Feature> {
        let vanilla = features::choices(self.dimension)
            .iter()
            .copied()
            .filter(|&k| features::searchable(k) && self.feature_supported(k, cx));
        self.pack_features().chain(vanilla).collect()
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
            let mut picker = SelectState::new(self.nearby_options(&choices, cx), None, window, cx)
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
        let source = Source {
            root,
            world,
            kind,
            packs: self.packs.active.clone(),
        };
        state.task = Some(cx.spawn(async move |view, cx| {
            Self::scan_nearby(query, source, generation, view, cx).await;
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

    /// Yield between worker requests so closing or replacing the query stops the scan.
    async fn scan_nearby(
        mut query: NearbySearch,
        source: Source,
        generation: u64,
        view: WeakEntity<SeedMap>,
        cx: &mut AsyncApp,
    ) {
        let mut next = query.next_region();
        while let Some(region) = next {
            let request = scan_region(source.clone(), region, query.bounds());
            let result = cx.background_spawn(request).await;
            next = Self::accept_nearby(&view, generation, &mut query, result, cx);
        }
    }

    fn accept_nearby(
        view: &WeakEntity<Self>,
        generation: u64,
        query: &mut NearbySearch,
        result: Result<Vec<Marker>, InvalidSlice>,
        cx: &mut AsyncApp,
    ) -> Option<Region> {
        let shown = query.hits().len();
        let failed = result.is_err();
        match result {
            Ok(markers) => query.accept(&markers),
            Err(error) => tracing::warn!(?error, "Nearby structure query failed"),
        }
        let (done, total) = query.progress();
        let next = if failed { None } else { query.next_region() };
        if next.is_some()
            && query.hits().len() == shown
            && !done.is_multiple_of((total / 20).max(1))
        {
            return next;
        }
        let active = view.update(cx, |map, cx| {
            cx.notify();
            map.chrome.nearby.update(generation, query, failed)
        });
        next.filter(|_| active.unwrap_or(false))
    }
}

#[derive(Clone)]
struct Source {
    root: DataRoot,
    world: World,
    kind: Feature,
    packs: super::ActivePacks,
}

async fn scan_region(
    source: Source,
    region: Region,
    bounds: Rect,
) -> Result<Vec<Marker>, InvalidSlice> {
    Renderer::acquire(LANES - 1)?
        .with_data_packs(source.packs)
        .structures_in(&source.root, source.world, region, bounds, &[source.kind])
        .await
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/lab/src/seed_map/overlays/nearby.rs"]
mod tests;
