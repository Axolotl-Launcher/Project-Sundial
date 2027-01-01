// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod session;
mod view;

use super::recipe_generator::RecipeGenerator;
use super::seed_map::SeedMap;
use crate::banner_designer::BannerDesigner;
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
const RECIPE_COVER: &[u8] = include_bytes!("recipe_generator/assets/cover.webp");
const COVER_WIDTH: f32 = 224.;
const COVER_HEIGHT: f32 = 112.;
const FILTER_WIDTH: f32 = 192.;
const SEARCH_MIN_WIDTH: f32 = 224.;

use crate::workshop::Workshop;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Tool {
    SeedMap,
    Workshop,
    BannerDesigner,
    RecipeGenerator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Category {
    Creation,
    Maintenance,
    World,
}

const TOOLS: [Tool; 4] = [
    Tool::SeedMap,
    Tool::Workshop,
    Tool::BannerDesigner,
    Tool::RecipeGenerator,
];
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
            Self::BannerDesigner => "banner-designer.title",
            Self::RecipeGenerator => "recipe-generator.title",
        }
    }

    fn description_key(self) -> &'static str {
        match self {
            Self::SeedMap => "lab.seed-map.description",
            Self::Workshop => "workshop.description",
            Self::BannerDesigner => "banner-designer.description",
            Self::RecipeGenerator => "lab.recipe-generator.description",
        }
    }

    fn category(self) -> Category {
        match self {
            Self::SeedMap => Category::World,
            Self::Workshop | Self::BannerDesigner | Self::RecipeGenerator => Category::Creation,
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
    banner_designer: session::ToolSession<BannerDesigner>,
    recipe_generator: session::ToolSession<RecipeGenerator>,
    last: Tool,
    root: Option<DataRoot>,
    search: Entity<InputState>,
    category: Picker<Option<Category>>,
    favorite_filter: Picker<FavoriteFilter>,
    favorites: BTreeSet<Tool>,
    covers: Option<[Entity<Cover>; TOOLS.len()]>,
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
            banner_designer: session::ToolSession::new(),
            recipe_generator: session::ToolSession::new(),
        }
    }

    pub fn refresh_language(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.category.update(cx, |picker, cx| {
            picker.set_items(category_options(cx), window, cx);
        });
        self.favorite_filter.update(cx, |picker, cx| {
            picker.set_items(favorite_options(cx), window, cx);
        });
        self.seed_map
            .update(cx, |lab, cx| lab.refresh_language(window, cx));
        self.banner_designer
            .update_active(cx, |lab, cx| lab.refresh_language(window, cx));
        self.recipe_generator
            .update_active(cx, |lab, cx| lab.refresh_language(window, cx));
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
            Some(Tool::BannerDesigner) => self.banner_designer.request(),
            Some(Tool::RecipeGenerator) => self.recipe_generator.request(),
            None => self.load_covers(cx),
        }
    }

    fn load_covers(&mut self, cx: &mut Context<'_, Self>) {
        if self.covers.is_none() {
            self.covers = Some(
                [
                    COVER,
                    include_bytes!("workshop/assets/cover.webp"),
                    include_bytes!("banner_designer/assets/cover.webp"),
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
        self.close_editors(cx);
    }

    fn close_tools(&mut self, cx: &mut App) {
        self.seed_map.update(cx, SeedMap::close);
        self.workshop.update(cx, Workshop::close);
    }

    fn close_editors(&mut self, cx: &mut App) {
        self.banner_designer.close(cx, BannerDesigner::close);
        self.recipe_generator.close(cx, RecipeGenerator::close);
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
        if axlauncher_ui::mode::reduced_motion(cx) {
            self.close_editors(cx);
        }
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
