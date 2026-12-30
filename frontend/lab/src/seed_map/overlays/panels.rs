// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Shared flyout state and the reserved space used by the map's overlays.

use super::{Feature, Marker, SeedMap, features};
use crate::picker::{OptionLabel, Picker};
use axlauncher_core::desktop::seed_map::{QueryError, discovery::NearbySearch};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{App, Div, Pixels, Point, SharedString, SurfaceLevels, Task, Window, div, px};
use std::cell::OnceCell;

/// Map surface toggles that do not change the generated world.
#[derive(Default)]
pub(super) struct Chrome {
    pub(super) nearby: Nearby,
    pub(super) names: bool,
    pub(super) layers_open: bool,
    pub(super) settings_open: bool,
    pub(super) grid: bool,
    pub(super) chunk_grid: bool,
    pub(super) expanded: bool,
    pub(super) measuring: bool,
}

/// Cached presentation data, rebuilt only when results or language change.
pub(super) struct NearbyRow {
    pub(super) marker: Marker,
    pub(super) direction: Point<Pixels>,
    pub(super) at: SharedString,
    pub(super) bearing: SharedString,
    pub(super) description: SharedString,
}

#[derive(Default)]
pub(super) struct Nearby {
    pub(super) open: bool,
    pub(super) choices: Vec<Feature>,
    pub(super) picker: Option<Picker<Feature>>,
    pub(super) kind: Option<Feature>,
    pub(super) radius: Option<usize>,
    pub(super) origin: [i32; 2],
    pub(super) hits: Vec<Marker>,
    pub(super) rows: OnceCell<Vec<NearbyRow>>,
    pub(super) preview: Option<Marker>,
    pub(super) progress: Option<(usize, usize)>,
    pub(super) error: Option<QueryError>,
    pub(super) generation: u64,
    pub(super) task: Option<Task<()>>,
}

impl Chrome {
    pub(super) fn dismiss_panels(&mut self) {
        self.settings_open = false;
        self.layers_open = false;
        self.nearby.close();
    }
}

impl Nearby {
    pub(super) fn radius_index(&self) -> usize {
        self.radius.unwrap_or(1)
    }

    pub(super) fn close(&mut self) {
        self.open = false;
        self.reset_results();
    }

    pub(super) fn reset_results(&mut self) {
        self.cancel();
        self.hits.clear();
        self.progress = None;
        self.error = None;
    }

    pub(super) fn cancel(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.task = None;
        self.rows.take();
        self.preview = None;
    }

    pub(super) fn hover(&mut self, generation: u64, marker: Marker, over: bool) -> bool {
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

    pub(super) fn update(
        &mut self,
        generation: u64,
        query: &NearbySearch,
        error: Option<QueryError>,
    ) -> bool {
        if !self.open || self.generation != generation {
            return false;
        }
        self.error = error;
        if self.hits != query.hits() {
            self.rows.take();
            self.hits.clear();
            self.hits.extend_from_slice(query.hits());
        }
        self.preview = self.preview.filter(|m| self.hits.contains(m));
        self.progress =
            (error.is_none() && query.next_region().is_some()).then(|| query.progress());
        true
    }
}

impl SeedMap {
    pub(super) fn refresh_nearby_labels(&mut self, window: &mut Window, cx: &mut App) {
        self.chrome.nearby.rows.take();
        let Some(picker) = &self.chrome.nearby.picker else {
            return;
        };
        picker.update(cx, |state, cx| {
            state.set_items(
                self.nearby_options(&self.chrome.nearby.choices, cx),
                window,
                cx,
            )
        });
    }

    pub(super) fn nearby_options(&self, kinds: &[Feature], cx: &App) -> Vec<OptionLabel<Feature>> {
        kinds
            .iter()
            .map(|&kind| {
                let name = self
                    .pack_structure(kind, cx)
                    .unwrap_or_else(|| features::label(kind, cx).into());
                OptionLabel::new(kind, name)
            })
            .collect()
    }
}

pub(super) const EDGE: f32 = 12.;

pub(super) fn floating(cx: &axlauncher_ui::App) -> Div {
    let surfaces = SurfaceLevels::current(cx);
    div()
        .absolute()
        .border_1()
        .border_color(surfaces.border)
        .rounded_md()
        .bg(surfaces.raised)
        .shadow(surfaces.float_shadow(cx))
        .occlude()
}

impl SeedMap {
    pub(super) fn short_map(&self) -> bool {
        self.camera.bounds.size.height < px(270.)
    }

    pub(super) fn show_bottom_bar(&self) -> bool {
        !self.short_map()
            || !(self.chrome.settings_open
                || self.chrome.nearby.open
                || self.popup_anchor().is_some())
    }

    pub(super) fn popup_anchor(&self) -> Option<([i32; 2], Point<Pixels>)> {
        let at = self.pin.filter(|_| {
            self.details.is_none() && !self.chrome.settings_open && !self.chrome.nearby.open
        })?;
        let screen = self.camera.screen(at);
        self.camera
            .bounds
            .dilate(px(12.))
            .contains(&screen)
            .then_some((at, screen))
    }

    pub(super) fn stop_measuring(&mut self) {
        self.chrome.measuring = false;
        self.ruler.clear();
    }
}
