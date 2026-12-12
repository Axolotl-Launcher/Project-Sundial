// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The lab keeps its seed map alive across sidebar navigation.

mod area;
mod biome_panel;
mod biomes;
mod camera;
mod details;
mod features;
mod gestures;
mod highlight;
mod icons;
mod items;
mod journal;
mod journal_view;
mod layouts;
mod mode;
mod ores;
mod overlays;
mod paint;
mod popup;
mod profiles;
mod rulers;
mod sharp;
mod split;
mod stage;
mod strip;
mod tiles;
mod toolbar;
mod tools;
mod view;

use axlauncher_core::desktop::data::DataRoot;
use axlauncher_core::desktop::seed_map::history::{SeedHistory, SeedSource};
use axlauncher_core::desktop::seed_map::{
    Dimension, Feature, InvalidSlice, Layers, WORLD_LIMIT, World, versions,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    App, Context, Entity, FocusHandle, IndexPath, InputEvent, InputState, Pixels, Point,
    SelectState, Window,
};
use camera::Camera;
use tiles::Tiles;

/// Map surface toggles that do not change the generated world.
#[derive(Default)]
struct Chrome {
    names: bool,
    layers_open: bool,
    settings_open: bool,
    grid: bool,
    chunk_grid: bool,
    expanded: bool,
    measuring: bool,
}

/// Java world types; the second is Large Biomes.
const EDITIONS: [&str; 2] = [
    "seed-map.edition.java",
    "seed-map.edition.java-large-biomes",
];

/// Elevations offered by the depth picker, matching the original seed map.
const ELEVATIONS: [i32; 3] = [128, 16, -32];

pub(super) struct Lab {
    root: Option<DataRoot>,
    layers: Layers,
    icons: icons::Icons,
    icons_loading: bool,
    chrome: Chrome,
    details: Option<Entity<details::Inspector>>,
    terrain: bool,
    contours: bool,
    seed: Entity<InputState>,
    coordinates: [Entity<InputState>; 2],
    version: Entity<SelectState<Vec<&'static str>>>,
    edition: Entity<SelectState<Vec<String>>>,
    depth: Entity<SelectState<Vec<String>>>,
    elevation: i32,
    dimension: Dimension,
    camera: Camera,
    world: Option<World>,
    tiles: Tiles,
    sharp: sharp::Sharp,
    layouts: layouts::MapLayouts,
    area: area::Area,
    split: split::Split,
    split_focus: FocusHandle,
    error: Option<InvalidSlice>,
    pointer: Option<Point<Pixels>>,
    drag: Option<gestures::Drag>,
    pin: Option<[i32; 2]>,
    pick: popup::Pick,
    part_focus: Option<usize>,
    ruler: Vec<[i32; 2]>,
    zoom_target: Option<(Point<Pixels>, f64)>,
    highlight: biome_panel::Highlight,
    biome_search: Entity<InputState>,
    history: SeedHistory,
    history_revision: u64,
    seed_source: Option<SeedSource>,
    seed_label: Option<String>,
    notice: Option<String>,
    marker_name: Entity<InputState>,
    marker_color: u32,
    drafting: bool,
    spawn: Option<[i32; 2]>,
    linked: Option<tools::Linked>,
    profiles: profiles::Profiles,
    mode: mode::Mode,
    ores: ores::OreLayer,
    ore_art: ores::OreArt,
    items: std::sync::Arc<items::Items>,
    items_loading: bool,
    focus: FocusHandle,
}

impl Lab {
    fn version_picker(
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<SelectState<Vec<&'static str>>> {
        let version =
            cx.new(|cx| SelectState::new(versions(), Some(IndexPath::default()), window, cx));
        cx.subscribe(
            &version,
            |this, _, _: &axlauncher_ui::SelectEvent<Vec<&'static str>>, cx| this.generate(cx),
        )
        .detach();
        version
    }

    fn depth_picker(
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<SelectState<Vec<String>>> {
        let depth = cx.new(|cx| {
            let labels = ELEVATIONS.map(|y| view::depth_label(y, cx)).to_vec();
            SelectState::new(labels, Some(IndexPath::default()), window, cx)
        });
        cx.subscribe(&depth, Self::depth_event).detach();
        depth
    }

    fn edition_picker(
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<SelectState<Vec<String>>> {
        let edition = cx.new(|cx| {
            let labels = EDITIONS
                .map(|key| crate::i18n::tr(cx, key).to_owned())
                .to_vec();
            SelectState::new(labels, Some(IndexPath::default()), window, cx)
        });
        cx.subscribe(
            &edition,
            |this, _, _: &axlauncher_ui::SelectEvent<Vec<String>>, cx| this.generate(cx),
        )
        .detach();
        edition
    }

    fn field(
        value: &'static str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Entity<InputState> {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        cx.subscribe(&input, Self::input_event).detach();
        input
    }

    pub(super) fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let version = Self::version_picker(window, cx);
        let depth = Self::depth_picker(window, cx);
        let edition = Self::edition_picker(window, cx);
        let marker_name = cx.new(|cx| {
            InputState::new(window, cx).placeholder(crate::i18n::tr(cx, "seed-map.marker-name"))
        });
        let biome_search = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe(&biome_search, Self::search_event).detach();
        Self {
            root: None,
            highlight: biome_panel::Highlight::default(),
            biome_search,
            history: SeedHistory::default(),
            history_revision: 0,
            seed_source: None,
            seed_label: None,
            notice: None,
            marker_name,
            marker_color: journal::MARKER_COLORS[0],
            drafting: false,
            layers: features::default_layers(),
            icons: icons::Icons::default(),
            icons_loading: false,
            chrome: Chrome::default(),
            details: None,
            terrain: true,
            contours: false,
            seed: Self::field("10292992", window, cx),
            coordinates: [Self::field("0", window, cx), Self::field("0", window, cx)],
            version,
            edition,
            depth,
            elevation: ELEVATIONS[0],
            dimension: Dimension::Overworld,
            camera: Camera::default(),
            world: None,
            tiles: Tiles::default(),
            sharp: sharp::Sharp::default(),
            layouts: layouts::MapLayouts::default(),
            area: area::Area::default(),
            split: split::Split::default(),
            split_focus: cx.focus_handle(),
            error: None,
            pointer: None,
            drag: None,
            pin: None,
            pick: popup::Pick::Point,
            part_focus: None,
            ruler: Vec::new(),
            zoom_target: None,
            spawn: None,
            linked: None,
            profiles: profiles::Profiles::default(),
            mode: mode::Mode::default(),
            ores: ores::OreLayer::with_default(),
            ore_art: ores::OreArt::default(),
            items: std::sync::Arc::default(),
            items_loading: false,
            focus: cx.focus_handle(),
        }
    }

    fn input_event(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::PressEnter { .. }) {
            self.generate(cx);
        }
    }

    fn depth_event(
        &mut self,
        depth: Entity<SelectState<Vec<String>>>,
        _: &axlauncher_ui::SelectEvent<Vec<String>>,
        cx: &mut Context<'_, Self>,
    ) {
        let chosen = depth.read(cx).selected_value().cloned();
        let picked = ELEVATIONS
            .into_iter()
            .find(|&y| chosen.as_deref() == Some(view::depth_label(y, cx).as_str()));
        if let Some(elevation) = picked {
            self.elevation = elevation;
            self.generate(cx);
        }
    }

    fn search_event(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::Change) {
            cx.notify();
        }
    }

    pub(super) fn open(&mut self, root: Option<DataRoot>, cx: &mut Context<'_, Self>) {
        self.root = root;
        self.load_history(cx);
        self.load_icons(cx);
        self.load_items(cx);
        if self.world.is_none() || self.error.is_some() {
            self.generate(cx);
        } else {
            self.refresh(cx);
        }
    }

    pub(super) fn close(&mut self) {
        self.root = None;
        self.tiles.stop();
        self.ores.stop();
        self.drag = None;
        self.pointer = None;
        self.zoom_target = None;
    }

    fn request(&self, cx: &App) -> Result<(World, [i32; 2]), InvalidSlice> {
        let [x, z] = self.coordinates.each_ref().map(|field| {
            field
                .read(cx)
                .value()
                .trim()
                .parse::<i32>()
                .map_err(|_| InvalidSlice::Coordinates)
        });
        let center = [x?, z?];
        if center
            .iter()
            .any(|v| !(-WORLD_LIMIT..=WORLD_LIMIT).contains(v))
        {
            return Err(InvalidSlice::Coordinates);
        }
        let version = self
            .version
            .read(cx)
            .selected_value()
            .ok_or(InvalidSlice::Version)?;
        let elevation = if self.dimension == Dimension::Overworld {
            self.elevation
        } else {
            ELEVATIONS[0]
        };
        let mut world = World::new(
            &self.seed.read(cx).value(),
            version,
            self.dimension,
            elevation,
        )?;
        world.terrain = self.terrain;
        world.contours = self.terrain && self.contours;
        world.layers = features::visible(self.layers, self.dimension);
        world.large_biomes = self.large_biomes(cx);
        Ok((world, center))
    }

    /// Whether the edition picker selects Large Biomes.
    pub(super) fn large_biomes(&self, cx: &App) -> bool {
        let large = crate::i18n::tr(cx, EDITIONS[1]);
        self.edition
            .read(cx)
            .selected_value()
            .is_some_and(|label| label == large)
    }

    fn generate(&mut self, cx: &mut Context<'_, Self>) {
        self.fit_dimension(cx);
        self.fit_mode(cx);
        let (world, center) = match self.request(cx) {
            Ok(request) => request,
            Err(error) => {
                self.error = Some(error);
                self.tiles.stop();
                cx.notify();
                return;
            }
        };
        if self.root.is_none() {
            self.error = Some(InvalidSlice::Engine("No launcher data directory".into()));
            cx.notify();
            return;
        }
        let previous = self.world;
        let new_seed = !previous.is_some_and(|old| old.same_seed(world));
        if previous != Some(world) {
            self.invalidate(world, cx);
            self.details = None;
            self.world = Some(world);
            self.ruler.clear();
            self.pin = self.pin.filter(|_| !new_seed);
            self.load_spawn(previous, cx);
        }
        if new_seed {
            self.record_seed(cx);
        }
        self.load_profile(cx);
        self.error = None;
        self.zoom_target = None;
        self.camera.move_to(center.map(f64::from));
        self.apply_tint(cx);
        self.refresh(cx);
    }
    fn invalidate(&mut self, world: World, cx: &mut App) {
        let same_map = self.world.is_some_and(|mut old| {
            old.layers = world.layers;
            old == world
        });
        if same_map {
            self.tiles.reset_markers();
        } else {
            self.tiles.clear(cx);
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/frontend/app/src/panel/lab.rs"]
mod tests;
