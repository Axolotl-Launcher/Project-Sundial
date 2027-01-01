// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod custom;
mod dialogs;
mod drag;
mod export;
mod icons;
mod inputs;
mod mutations;
mod options;
mod palette;
mod persistence;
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
use inputs::{Inputs, make_picker, set_input};
use resources::{LoadedResources, load_version_data};
use resources::{
    category_options, result_count_max, result_count_slot, trim_options, type_label, type_options,
};
use stage::Stage;

enum Persistence {
    Loading,
    Ready,
    ReadOnly,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PaletteTab {
    Items,
    Tags,
}

type Editing = Option<Option<String>>;

pub struct RecipeGenerator {
    root: Option<DataRoot>,
    pub(super) project: RecipeProject,
    persistence: Persistence,
    io: persistence::ProjectIo,
    export_task: Option<axlauncher_ui::Task<()>>,
    bundle: Option<Arc<lab_minecraft::Bundle>>,
    pub(super) resources: Option<Arc<LoadedVersionResources>>,
    pub(super) context: Arc<SlotContext>,
    pub(super) palette_items: Vec<ItemInfo>,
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
    pub(super) can_reset: bool,
    syncing: bool,
    pub(super) pending_sync: bool,
}

impl RecipeGenerator {
    pub fn new(window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let project = RecipeProject::default();
        let version = JavaVersionId::parse(&project.selected_version)
            .unwrap_or(axlauncher_lab_minecraft::LATEST_JAVA_VERSION);
        let recipe_type = coerce_recipe_type_for_version(None, version);
        let version_options = resources::version_options(cx);
        let type_options = type_options(version, cx);
        let category_options = category_options(recipe_type, cx);
        let name_mode_options = resources::name_mode_options(cx);
        let trim_options = trim_options(cx);
        let potion_options = vec![OptionLabel::new(
            String::new(),
            tr(cx, "recipe-generator.brewing.any"),
        )];
        let mut this = Self {
            root: None,
            project,
            persistence: Persistence::Ready,
            io: persistence::ProjectIo::default(),
            bundle: None,
            resources: None,
            context: Arc::new(SlotContext::empty()),
            palette_items: Vec::new(),
            potions: Vec::new(),
            potion_labels: HashMap::new(),
            potion_items: Vec::new(),
            icons: Icons::default(),
            generation: 0,
            export_task: None,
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
            can_reset: false,
            syncing: false,
            pending_sync: true,
        };
        this.subscribe_all(cx);
        this
    }

    pub fn open(&mut self, root: Option<DataRoot>, cx: &mut Context<'_, Self>) {
        self.close(cx);
        self.error = None;
        self.can_reset = false;
        self.root = root.clone();
        let Some(root) = root else {
            return;
        };
        self.load_project(root, cx);
        cx.notify();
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
                let key = project_error_key(&error);
                tracing::warn!(error_kind = key, "Recipe generator project load failed");
                self.error = Some(tr(cx, key).to_string());
                self.persistence = Persistence::ReadOnly;
                self.can_reset = matches!(
                    error,
                    axlauncher_core::desktop::recipe_generator::RecipeGeneratorError::Parse { .. }
                        | axlauncher_core::desktop::recipe_generator::RecipeGeneratorError::InvalidProject { .. }
                );
            }
        }
        self.pending_sync = true;
        self.load_resources(cx);
        cx.notify();
    }

    pub(super) fn reset_project(&mut self, cx: &mut Context<'_, Self>) {
        if !self.can_reset || self.root.is_none() {
            return;
        }
        self.can_reset = false;
        self.error = None;
        self.project = RecipeProject::default();
        self.persistence = Persistence::Ready;
        self.stage = Stage::default();
        self.editing_item = None;
        self.editing_tag = None;
        self.rebuild_context();
        self.pending_sync = true;
        self.load_resources(cx);
        self.schedule_save(cx);
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<'_, Self>) {
        self.io.invalidate();
        self.export_task = None;
        self.generation += 1;
        self.root = None;
        self.can_reset = false;
        self.persistence = Persistence::ReadOnly;
        self.context = Arc::new(SlotContext::empty());
        self.potions.clear();
        self.potion_items.clear();
        self.potion_labels.clear();
        self.project = RecipeProject::default();
        self.bundle = None;
        self.resources = None;
        self.icons.clear(cx);
        self.editing_item = None;
        self.editing_tag = None;
        self.stage = Stage::default();
        self.palette_items.clear();
    }

    pub fn refresh_language(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.inputs.refresh_language(window, cx);
        self.version.update(cx, |picker, cx| {
            picker.set_items(resources::version_options(cx), window, cx);
        });
        self.name_mode.update(cx, |picker, cx| {
            picker.set_items(resources::name_mode_options(cx), window, cx);
        });
        self.trim_pattern.update(cx, |picker, cx| {
            picker.set_items(trim_options(cx), window, cx);
        });
        self.pending_sync = true;
        self.load_resources(cx);
        cx.notify();
    }

    pub(super) fn selected_version(&self) -> JavaVersionId {
        JavaVersionId::parse(&self.project.selected_version)
            .unwrap_or(axlauncher_lab_minecraft::LATEST_JAVA_VERSION)
    }

    pub(super) fn recipe(&self) -> Option<&RecipeState> {
        self.project
            .recipes
            .iter()
            .find(|recipe| recipe.id == self.project.selected_recipe_id)
            .or_else(|| self.project.recipes.first())
    }

    pub(super) fn recipe_mut(&mut self) -> Option<&mut RecipeState> {
        let id = self.project.selected_recipe_id.clone();
        let recipes = &mut self.project.recipes;
        if let Some(index) = recipes.iter().position(|recipe| recipe.id == id) {
            return recipes.get_mut(index);
        }
        recipes.first_mut()
    }

    pub(super) fn generated_json(&self) -> Option<serde_json::Value> {
        let recipe = self.recipe()?;
        axlauncher_recipe::generate_java_recipe(recipe, self.selected_version(), &self.context).ok()
    }

    fn recipe_title(
        naming: Option<&ResolvedRecipeNaming>,
        fallback: impl FnOnce() -> String,
    ) -> String {
        naming
            .map(|name| &name.sidebar_title)
            .filter(|title| !title.is_empty())
            .cloned()
            .unwrap_or_else(fallback)
    }

    pub(super) fn naming(&self) -> Option<ResolvedRecipeNaming> {
        let recipe = self.recipe()?;
        Some(get_current_recipe_name(
            recipe,
            &self.project.recipes,
            &self.context,
        ))
    }

    fn load_resources(&mut self, cx: &mut Context<'_, Self>) {
        if !matches!(self.persistence, Persistence::Ready) {
            return;
        }
        let Some(root) = self.root.clone() else {
            return;
        };
        let version = self.selected_version();
        let locale = crate::i18n::language(cx).to_string();
        self.generation += 1;
        let generation = self.generation;
        let task = cx.background_spawn(async move {
            let bundle = lab_minecraft::bundle(&root)?;
            let resources = load_version_data(bundle.resources(), version, &locale)?;
            Ok((bundle, resources))
        });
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
        result: Result<(Arc<lab_minecraft::Bundle>, LoadedResources), String>,
        cx: &mut Context<'_, Self>,
    ) {
        if generation != self.generation {
            return;
        }
        match result {
            Ok((bundle, (resources, textures, palette, potions, potion_names, potion_items))) => {
                self.bundle = Some(bundle);
                self.resources = Some(resources);
                self.icons.set_textures(textures, cx);
                self.palette_items = palette;
                self.potions = potions;
                self.potion_items = potion_items;
                self.rebuild_context();
                self.pending_sync = true;
                self.potion_labels = potion_names;
                self.clear_resource_error(cx);
            }
            Err(_) => {
                tracing::warn!(
                    error_kind = "resources",
                    "Recipe generator resource load failed"
                );
                self.error
                    .get_or_insert_with(|| tr(cx, "recipe-generator.error.resources").to_string());
            }
        }
        cx.notify();
    }

    fn clear_resource_error(&mut self, cx: &App) {
        if self.error.as_deref() == Some(tr(cx, "recipe-generator.error.resources")) {
            self.error = None;
        }
    }

    pub(super) fn rebuild_context(&mut self) {
        if let Some(resources) = &self.resources {
            self.context = Arc::new(SlotContext::from_parts(
                self.palette_items.iter().cloned(),
                resources.vanilla_tags(),
                &self.project.custom_items,
                &self.project.custom_tags,
            ));
        }
    }
}

fn project_error_key(
    error: &axlauncher_core::desktop::recipe_generator::RecipeGeneratorError,
) -> &'static str {
    use axlauncher_core::desktop::recipe_generator::RecipeGeneratorError;
    match error {
        RecipeGeneratorError::RefusedSchema { .. } => "recipe-generator.error.unsupported-schema",
        RecipeGeneratorError::Parse { .. } | RecipeGeneratorError::InvalidProject { .. } => {
            "recipe-generator.error.invalid-project"
        }
        RecipeGeneratorError::Write { .. } => "recipe-generator.error.save",
        _ => "recipe-generator.error.load",
    }
}

#[cfg(test)]
#[path = "../../../tests/frontend/lab/src/recipe_generator.rs"]
mod tests;
