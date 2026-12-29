// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The lab's tool picker, as the original lab index; entering a tool shows it in place.

mod view;

use super::recipe_generator::RecipeGenerator;
use super::seed_map::SeedMap;
use crate::cover::Cover;
use crate::i18n::tr;
use crate::picker::{OptionLabel, Picker};
use axlauncher_core::desktop::data::DataRoot;
use axlauncher_ui::{
    App, AppContext, Context, Entity, IndexPath, InputEvent, InputState, SelectEvent, SelectState,
    Window,
};
use std::collections::BTreeSet;

const COVER: &[u8] = include_bytes!("seed_map/icons/seed-map-cover.webp");
const RECIPE_COVER: &[u8] =
    include_bytes!("../../../backend/owners/lab/recipe/assets/crafting.png");
const COVER_WIDTH: f32 = 224.;
const COVER_HEIGHT: f32 = 112.;
const FILTER_WIDTH: f32 = 192.;
const SEARCH_MIN_WIDTH: f32 = 224.;

use crate::workshop::Workshop;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Tool {
    SeedMap,
    Workshop,
    RecipeGenerator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Category {
    Creation,
    Maintenance,
    World,
}

const TOOLS: [Tool; 3] = [Tool::SeedMap, Tool::Workshop, Tool::RecipeGenerator];
const CATEGORIES: [Option<Category>; 4] = [
    None,
    Some(Category::Creation),
    Some(Category::Maintenance),
    Some(Category::World),
];
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum FavoriteFilter {
    #[default]
    All,
    Favorite,
    NotFavorite,
}

impl Tool {
    fn title_key(self) -> &'static str {
        match self {
            Self::SeedMap => "seed-map.title",
            Self::Workshop => "workshop.title",
            Self::RecipeGenerator => "recipe-generator.title",
        }
    }

    fn description_key(self) -> &'static str {
        match self {
            Self::SeedMap => "lab.seed-map.description",
            Self::Workshop => "workshop.description",
            Self::RecipeGenerator => "lab.recipe-generator.description",
        }
    }

    fn category(self) -> Category {
        match self {
            Self::SeedMap => Category::World,
            Self::Workshop | Self::RecipeGenerator => Category::Creation,
        }
    }
}

fn category_key(category: Option<Category>) -> &'static str {
    match category {
        None => "lab.category.all",
        Some(Category::Creation) => "lab.category.creation",
        Some(Category::Maintenance) => "lab.category.maintenance",
        Some(Category::World) => "lab.category.world",
    }
}

pub struct LabHome {
    tool: Option<Tool>,
    seed_map: Entity<SeedMap>,
    workshop: Entity<Workshop>,
    recipe_generator: Entity<RecipeGenerator>,
    last: Tool,
    root: Option<DataRoot>,
    search: Entity<InputState>,
    category: Picker<Option<Category>>,
    favorite_filter: Picker<FavoriteFilter>,
    favorites: BTreeSet<Tool>,
    covers: Option<[Entity<Cover>; 3]>,
}

fn category_options(cx: &App) -> Vec<OptionLabel<Option<Category>>> {
    CATEGORIES
        .into_iter()
        .map(|category| OptionLabel::new(category, tr(cx, category_key(category))))
        .collect()
}

fn favorite_options(cx: &App) -> Vec<OptionLabel<FavoriteFilter>> {
    [
        (FavoriteFilter::All, "lab.favorite-filter.all"),
        (FavoriteFilter::Favorite, "lab.favorite-filter.favorite"),
        (
            FavoriteFilter::NotFavorite,
            "lab.favorite-filter.unfavorite",
        ),
    ]
    .into_iter()
    .map(|(filter, key)| OptionLabel::new(filter, tr(cx, key)))
    .collect()
}

fn picker<T: Clone + PartialEq + 'static>(
    options: Vec<OptionLabel<T>>,
    window: &mut Window,
    cx: &mut Context<'_, LabHome>,
) -> Picker<T> {
    let state = cx.new(|cx| SelectState::new(options, Some(IndexPath::default()), window, cx));
    cx.subscribe(&state, |_, _, _: &SelectEvent<_>, cx| cx.notify())
        .detach();
    state
}

impl LabHome {
    pub fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(tr(cx, "lab.search")));
        cx.subscribe(&search, Self::search_event).detach();
        Self {
            tool: None,
            seed_map: cx.new(|cx| SeedMap::new(window, cx)),
            root: None,
            search,
            category: picker(category_options(cx), window, cx),
            favorite_filter: picker(favorite_options(cx), window, cx),
            favorites: BTreeSet::new(),
            covers: None,
            last: Tool::SeedMap,
            workshop: cx.new(|cx| Workshop::new(window, cx)),
            recipe_generator: cx.new(|cx| RecipeGenerator::new(window, cx)),
        }
    }

    /// The retained Lab views use the shell's newly selected language.
    pub fn refresh_language(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.category.update(cx, |picker, cx| {
            picker.set_items(category_options(cx), window, cx);
        });
        self.favorite_filter.update(cx, |picker, cx| {
            picker.set_items(favorite_options(cx), window, cx);
        });
        self.seed_map
            .update(cx, |lab, cx| lab.refresh_language(window, cx));
        self.recipe_generator
            .update(cx, |lab, cx| lab.refresh_language(window, cx));
        cx.notify();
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

    pub fn open(&mut self, root: Option<DataRoot>, cx: &mut Context<'_, Self>) {
        self.root = root.clone();
        match self.tool {
            Some(Tool::SeedMap) => self.seed_map.update(cx, |lab, cx| lab.open(root, cx)),
            Some(Tool::Workshop) => self.workshop.update(cx, |view, cx| view.open(root, cx)),
            Some(Tool::RecipeGenerator) => self
                .recipe_generator
                .update(cx, |view, cx| view.open(root, cx)),
            None => self.load_covers(cx),
        }
    }

    fn load_covers(&mut self, cx: &mut Context<'_, Self>) {
        if self.covers.is_none() {
            self.covers = Some(
                [
                    COVER,
                    include_bytes!("workshop/assets/cover.webp"),
                    RECIPE_COVER,
                ]
                .map(|bytes| Cover::load(bytes, cx)),
            );
            cx.notify();
        }
    }

    pub fn close(&mut self, cx: &mut App) {
        self.covers = None;
        self.close_tools(cx);
    }

    fn close_tools(&mut self, cx: &mut App) {
        self.seed_map.update(cx, SeedMap::close);
        self.workshop.update(cx, Workshop::close);
        self.recipe_generator.update(cx, RecipeGenerator::close);
    }

    fn enter(&mut self, tool: Tool, cx: &mut Context<'_, Self>) {
        self.tool = Some(tool);
        self.last = tool;
        self.open(self.root.clone(), cx);
        cx.notify();
    }

    pub fn open_schematic(
        &mut self,
        path: std::path::PathBuf,
        root: Option<DataRoot>,
        cx: &mut Context<'_, Self>,
    ) {
        self.close(cx);
        self.root = root;
        self.enter(Tool::Workshop, cx);
        self.workshop.update(cx, |w, cx| w.load(path, cx));
    }

    pub fn tool_title(&self, cx: &App) -> Option<&'static str> {
        self.tool.map(|tool| tr(cx, tool.title_key()))
    }

    pub fn back(&mut self, cx: &mut Context<'_, Self>) {
        self.tool = None;
        self.close_tools(cx);
        self.load_covers(cx);
        cx.notify();
    }

    fn toggle_favorite(&mut self, tool: Tool, cx: &mut Context<'_, Self>) {
        if !self.favorites.remove(&tool) {
            self.favorites.insert(tool);
        }
        cx.notify();
    }

    fn favorite_filter(&self, cx: &App) -> FavoriteFilter {
        self.favorite_filter
            .read(cx)
            .selected_value()
            .copied()
            .unwrap_or_default()
    }

    /// Tools matching the search and both filters, favorites first.
    fn visible(&self, cx: &App) -> Vec<Tool> {
        let query = self.search.read(cx).value().trim().to_lowercase();
        let category = self.category.read(cx).selected_value().copied().flatten();
        let favorite_filter = self.favorite_filter(cx);
        let mut tools = TOOLS
            .into_iter()
            .filter(|tool| category.is_none_or(|category| tool.category() == category))
            .filter(|tool| match favorite_filter {
                FavoriteFilter::Favorite => self.favorites.contains(tool),
                FavoriteFilter::NotFavorite => !self.favorites.contains(tool),
                FavoriteFilter::All => true,
            })
            .filter(|tool| {
                let text = format!(
                    "{} {}",
                    tr(cx, tool.title_key()),
                    tr(cx, tool.description_key())
                );
                query.is_empty() || text.to_lowercase().contains(&query)
            })
            .collect::<Vec<_>>();
        tools.sort_by_key(|tool| !self.favorites.contains(tool));
        tools
    }
}

#[cfg(test)]
#[path = "../../../tests/frontend/lab/src/lab_home.rs"]
mod tests;
