// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The recipe generator tool: recipes, slot layouts and datapack export.

mod custom;
mod dialogs;
mod drag;
mod export;
mod icons;
mod inputs;
mod mutations;
mod options;
mod paint;
mod palette;
mod resources;
mod sidebar;
mod stage;
mod state;
mod view;

use std::collections::HashMap;
use std::sync::Arc;

use axlauncher_core::desktop::{data::DataRoot, lab_minecraft};
use axlauncher_lab_minecraft::{ItemInfo, JavaVersionId, LoadedVersionResources, PotionItem};
use axlauncher_recipe::{
    BrewingState, CustomTag, NameMode, RecipeIssue, RecipeProject, RecipeSlot, RecipeState,
    RecipeType, ResolvedRecipeNaming, SlotContext, SlotValue, TRIM_PATTERNS, TagEntryKind,
    TagValue, coerce_recipe_type_for_version, get_current_recipe_name, get_recipe_category_options,
    get_supported_recipe_types, switch_project_version, validate_recipe,
};
use axlauncher_ui::{
    App, AppContext, Context, Entity, IndexPath, InputEvent, InputState, SelectEvent, SelectState,
    Window,
};

use crate::i18n::tr;
use crate::picker::{OptionLabel, Picker};

use icons::Icons;
use inputs::{Inputs, make_picker};
use resources::{LoadedResources, load_version_data};
use resources::{
    category_key, category_options, result_count_max, result_count_slot, trim_options, type_key,
    type_options,
};
use stage::Stage;

/// How the saved project is written.
enum Persistence {
    Ready,
    ReadOnly,
}

/// One resolved palette entry for the selected version.
pub(super) struct PaletteItem {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) texture: Option<String>,
}

/// Which palette tab is showing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PaletteTab {
    Items,
    Tags,
}

/// The custom item or tag form being edited: `None` hidden, `Some(None)` new, `Some(Some(uid))` edit.
type Editing = Option<Option<String>>;

/// The recipe generator tool view.
pub struct RecipeGenerator {
    root: Option<DataRoot>,
    pub(super) project: RecipeProject,
    persistence: Persistence,
    bundle: Option<Arc<lab_minecraft::Bundle>>,
    pub(super) resources: Option<Arc<LoadedVersionResources>>,
    pub(super) context: Arc<SlotContext>,
    pub(super) palette_items: Vec<PaletteItem>,
    pub(super) potions: Vec<String>,
    pub(super) potion_labels: HashMap<String, String>,
    pub(super) potion_items: Vec<PotionItem>,
    icons: Icons,
    generation: u64,
    stage: Stage,

    pub(super) version: Picker<JavaVersionId>,
    pub(super) recipe_type: Picker<RecipeType>,
    pub(super) category: Picker<String>,
    pub(super) name_mode: Picker<NameMode>,
    pub(super) trim_pattern: Picker<String>,
    pub(super) potion_pickers: [Picker<String>; 3],

    inputs: Inputs,

    pub(super) palette_tab: PaletteTab,
    pub(super) editing_item: Editing,
    pub(super) editing_tag: Editing,
    pub(super) error: Option<String>,
    syncing: bool,
    pub(super) pending_sync: bool,
}

impl RecipeGenerator {
    /// Builds the tool with default state; data loads once a root is opened.
    pub fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let project = RecipeProject::default();
        let version = JavaVersionId::parse(&project.selected_version)
            .unwrap_or(axlauncher_lab_minecraft::LATEST_JAVA_VERSION);
        let recipe_type = coerce_recipe_type_for_version(None, version);
        let version_options = axlauncher_lab_minecraft::JAVA_VERSIONS
            .iter()
            .map(|meta| {
                OptionLabel::new(
                    meta.id,
                    tr(cx, "recipe-generator.version-label").replace("{version}", meta.id.as_str()),
                )
            })
            .collect();
        let type_options = type_options(version, cx);
        let category_options = category_options(recipe_type, cx);
        let name_mode_options = vec![
            OptionLabel::new(NameMode::Auto, tr(cx, "recipe-generator.name-mode.auto")),
            OptionLabel::new(
                NameMode::Manual,
                tr(cx, "recipe-generator.name-mode.manual"),
            ),
        ];
        let trim_options = trim_options(cx);
        let potion_options = vec![OptionLabel::new(
            String::new(),
            tr(cx, "recipe-generator.brewing.any"),
        )];
        let mut this = Self {
            root: None,
            project,
            persistence: Persistence::Ready,
            bundle: None,
            resources: None,
            context: Arc::new(SlotContext::empty()),
            palette_items: Vec::new(),
            potions: Vec::new(),
            potion_labels: HashMap::new(),
            potion_items: Vec::new(),
            icons: Icons::default(),
            generation: 0,
            stage: Stage::default(),
            version: make_picker(version_options, &version, window, cx),
            recipe_type: make_picker(type_options, &recipe_type, window, cx),
            category: make_picker(category_options, &String::new(), window, cx),
            name_mode: make_picker(name_mode_options, &NameMode::Auto, window, cx),
            trim_pattern: make_picker(trim_options, &String::new(), window, cx),
            potion_pickers: std::array::from_fn(|_| {
                make_picker(potion_options.clone(), &String::new(), window, cx)
            }),
            inputs: Inputs::new(window, cx),
            palette_tab: PaletteTab::Items,
            editing_item: None,
            editing_tag: None,
            error: None,
            syncing: false,
            pending_sync: true,
        };
        this.subscribe_all(cx);
        this
    }

    /// Opens the tool for a data root and loads the saved project.
    pub fn open(&mut self, root: Option<DataRoot>, cx: &mut Context<'_, Self>) {
        self.root = root.clone();
        let Some(root) = root else {
            return;
        };
        match lab_minecraft::bundle(&root) {
            Ok(bundle) => self.bundle = Some(bundle),
            Err(error) => self.error = Some(error),
        }
        let task =
            cx.background_spawn(
                async move { axlauncher_core::desktop::recipe_generator::load(&root) },
            );
        cx.spawn(async move |view, cx| {
            let result = task.await;
            view.update(cx, |this, cx| this.project_loaded(result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Recipe generator closed"));
        })
        .detach();
    }

    fn project_loaded(
        &mut self,
        result: Result<
            RecipeProject,
            axlauncher_core::desktop::recipe_generator::RecipeGeneratorError,
        >,
        cx: &mut Context<'_, Self>,
    ) {
        match result {
            Ok(project) => {
                self.project = project;
                self.persistence = Persistence::Ready;
            }
            Err(error) => {
                self.error = Some(error.to_string());
                self.persistence = Persistence::ReadOnly;
            }
        }
        self.pending_sync = true;
        self.load_resources(cx);
        cx.notify();
    }

    /// Releases cached data when leaving the tool.
    pub fn close(&mut self, _: &mut Context<'_, Self>) {
        self.bundle = None;
        self.resources = None;
        self.icons = Icons::default();
        self.stage = Stage::default();
        self.palette_items.clear();
    }

    /// Re-resolves localized names after the interface language changed.
    pub fn refresh_language(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) {
        self.pending_sync = true;
        self.load_resources(cx);
        cx.notify();
    }

    /// The selected version as parsed from the project.
    pub(super) fn selected_version(&self) -> JavaVersionId {
        JavaVersionId::parse(&self.project.selected_version)
            .unwrap_or(axlauncher_lab_minecraft::LATEST_JAVA_VERSION)
    }

    /// The currently edited recipe.
    pub(super) fn recipe(&self) -> Option<&RecipeState> {
        self.project
            .recipes
            .iter()
            .find(|recipe| recipe.id == self.project.selected_recipe_id)
            .or_else(|| self.project.recipes.first())
    }

    /// Mutable access to the currently edited recipe.
    pub(super) fn recipe_mut(&mut self) -> Option<&mut RecipeState> {
        let id = self.project.selected_recipe_id.clone();
        let recipes = &mut self.project.recipes;
        if let Some(index) = recipes.iter().position(|recipe| recipe.id == id) {
            return recipes.get_mut(index);
        }
        recipes.first_mut()
    }

    /// Generated recipe JSON for the selected recipe, when valid enough to build.
    pub(super) fn generated_json(&self) -> Option<serde_json::Value> {
        let recipe = self.recipe()?;
        axlauncher_recipe::generate_java_recipe(recipe, self.selected_version(), &self.context).ok()
    }

    /// Validation issues for the selected recipe.
    pub(super) fn issues(&self) -> Vec<RecipeIssue> {
        self.recipe()
            .map(|recipe| validate_recipe(recipe, self.selected_version(), &self.context))
            .unwrap_or_default()
    }

    /// Resolved file name and sidebar title for the selected recipe.
    pub(super) fn naming(&self) -> Option<ResolvedRecipeNaming> {
        let recipe = self.recipe()?;
        Some(get_current_recipe_name(
            recipe,
            &self.project.recipes,
            &self.context,
        ))
    }

    /// Whether every recipe passes validation and can be exported.
    pub(super) fn all_valid(&self) -> bool {
        let version = self.selected_version();
        self.project
            .recipes
            .iter()
            .all(|recipe| validate_recipe(recipe, version, &self.context).is_empty())
    }

    fn load_resources(&mut self, cx: &mut Context<'_, Self>) {
        let Some(bundle) = self.bundle.clone() else {
            return;
        };
        let version = self.selected_version();
        let locale = crate::i18n::language(cx).to_string();
        self.generation += 1;
        let generation = self.generation;
        let task =
            cx.background_spawn(
                async move { load_version_data(bundle.resources(), version, &locale) },
            );
        cx.spawn(async move |view, cx| {
            let result = task.await;
            view.update(cx, |this, cx| this.resources_loaded(generation, result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Recipe generator closed"));
        })
        .detach();
    }

    fn resources_loaded(
        &mut self,
        generation: u64,
        result: Result<LoadedResources, String>,
        cx: &mut Context<'_, Self>,
    ) {
        if generation != self.generation {
            return;
        }
        match result {
            Ok((resources, textures, palette, potions, potion_names, potion_items)) => {
                self.resources = Some(resources);
                self.icons.set_textures(textures);
                self.palette_items = palette;
                self.potions = potions;
                self.potion_items = potion_items;
                self.rebuild_context();
                self.pending_sync = true;
                self.potion_labels = potion_names;
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
        cx.notify();
    }

    /// Rebuilds the slot context after resources or custom entries changed.
    pub(super) fn rebuild_context(&mut self) {
        if let Some(resources) = &self.resources {
            self.context = Arc::new(SlotContext::new(
                resources,
                &self.project.custom_items,
                &self.project.custom_tags,
            ));
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/frontend/lab/src/recipe_generator.rs"]
mod tests;
