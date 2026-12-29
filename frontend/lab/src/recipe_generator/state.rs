// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Event handlers and project mutations for the recipe generator.

use super::*;

impl RecipeGenerator {
    pub(super) fn subscribe_all(&mut self, cx: &mut Context<'_, Self>) {
        let inputs = &self.inputs;
        for input in [
            &inputs.group,
            &inputs.name,
            &inputs.experience,
            &inputs.cooking_time,
            &inputs.result_count,
            &inputs.predicates[0],
            &inputs.predicates[1],
            &inputs.predicates[2],
            &inputs.search,
            &inputs.custom_item_id,
            &inputs.custom_item_name,
            &inputs.custom_item_texture,
            &inputs.custom_tag_id,
            &inputs.custom_tag_values,
        ] {
            cx.subscribe(input, Self::field_event).detach();
        }
        cx.subscribe(&self.version, Self::version_event).detach();
        cx.subscribe(&self.recipe_type, Self::type_event).detach();
        cx.subscribe(&self.category, Self::category_event).detach();
        cx.subscribe(&self.name_mode, Self::name_mode_event)
            .detach();
        cx.subscribe(&self.trim_pattern, Self::trim_event).detach();
        cx.subscribe(
            &self.potion_pickers[0],
            |this, _, event: &SelectEvent<_>, cx| {
                this.potion_event(0, event, cx);
            },
        )
        .detach();
        cx.subscribe(
            &self.potion_pickers[1],
            |this, _, event: &SelectEvent<_>, cx| {
                this.potion_event(1, event, cx);
            },
        )
        .detach();
        cx.subscribe(
            &self.potion_pickers[2],
            |this, _, event: &SelectEvent<_>, cx| {
                this.potion_event(2, event, cx);
            },
        )
        .detach();
    }

    fn field_event(
        &mut self,
        _: Entity<InputState>,
        event: &InputEvent,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(event, InputEvent::Change) && !self.syncing {
            self.apply_fields(cx);
        }
    }

    fn version_event(
        &mut self,
        _: Entity<SelectState<Vec<OptionLabel<JavaVersionId>>>>,
        _: &SelectEvent<Vec<OptionLabel<JavaVersionId>>>,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(&version) = self.version.read(cx).selected_value() else {
            return;
        };
        if version.as_str() == self.project.selected_version {
            return;
        }
        switch_project_version(&mut self.project, version);
        self.load_resources(cx);
        self.pending_sync = true;
        self.schedule_save(cx);
        cx.notify();
    }

    fn type_event(
        &mut self,
        _: Entity<SelectState<Vec<OptionLabel<RecipeType>>>>,
        _: &SelectEvent<Vec<OptionLabel<RecipeType>>>,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(&recipe_type) = self.recipe_type.read(cx).selected_value() else {
            return;
        };
        let Some(recipe) = self.recipe_mut() else {
            return;
        };
        if recipe.recipe_type == recipe_type {
            return;
        }
        recipe.recipe_type = recipe_type;
        recipe.slots.clear();
        recipe.category.clear();
        self.pending_sync = true;
        self.recipe_edited(cx);
    }

    fn category_event(
        &mut self,
        _: Entity<SelectState<Vec<OptionLabel<String>>>>,
        _: &SelectEvent<Vec<OptionLabel<String>>>,
        cx: &mut Context<'_, Self>,
    ) {
        let value = self
            .category
            .read(cx)
            .selected_value()
            .cloned()
            .unwrap_or_default();
        if let Some(recipe) = self.recipe_mut()
            && recipe.category != value
        {
            recipe.category = value;
            self.recipe_edited(cx);
        }
    }

    fn name_mode_event(
        &mut self,
        _: Entity<SelectState<Vec<OptionLabel<NameMode>>>>,
        _: &SelectEvent<Vec<OptionLabel<NameMode>>>,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(&mode) = self.name_mode.read(cx).selected_value() else {
            return;
        };
        if let Some(recipe) = self.recipe_mut()
            && recipe.name_mode != mode
        {
            recipe.name_mode = mode;
            self.recipe_edited(cx);
        }
    }

    fn trim_event(
        &mut self,
        _: Entity<SelectState<Vec<OptionLabel<String>>>>,
        _: &SelectEvent<Vec<OptionLabel<String>>>,
        cx: &mut Context<'_, Self>,
    ) {
        let value = self
            .trim_pattern
            .read(cx)
            .selected_value()
            .cloned()
            .unwrap_or_default();
        if let Some(recipe) = self.recipe_mut()
            && recipe.smithing.trim_pattern != value
        {
            recipe.smithing.trim_pattern = value;
            self.recipe_edited(cx);
        }
    }

    fn potion_event(
        &mut self,
        index: usize,
        _: &SelectEvent<Vec<OptionLabel<String>>>,
        cx: &mut Context<'_, Self>,
    ) {
        let value = self.potion_pickers[index]
            .read(cx)
            .selected_value()
            .cloned()
            .unwrap_or_default();
        let Some(recipe) = self.recipe_mut() else {
            return;
        };
        let brewing = recipe.brewing.get_or_insert_with(BrewingState::default);
        let slot = match index {
            0 => &mut brewing.input_potion,
            1 => &mut brewing.reagent_potion,
            _ => &mut brewing.output_potion,
        };
        if *slot != value {
            *slot = value;
            self.recipe_edited(cx);
        }
    }

    /// Copies edited field values into the selected recipe.
    fn apply_fields(&mut self, cx: &mut Context<'_, Self>) {
        let group = self.inputs.group.read(cx).value().to_string();
        let name = self.inputs.name.read(cx).value().to_string();
        let experience = self
            .inputs
            .experience
            .read(cx)
            .value()
            .trim()
            .parse::<f64>()
            .unwrap_or(0.)
            .max(0.);
        let cooking = self
            .inputs
            .cooking_time
            .read(cx)
            .value()
            .trim()
            .parse::<u32>()
            .ok();
        let count = self
            .inputs
            .result_count
            .read(cx)
            .value()
            .trim()
            .parse::<u32>()
            .ok();
        let predicates: [String; 3] =
            std::array::from_fn(|index| self.inputs.predicates[index].read(cx).value().to_string());
        let Some(recipe) = self.recipe_mut() else {
            return;
        };
        recipe.group = group;
        recipe.name = name;
        recipe.cooking.experience = experience;
        if recipe.cooking.time.is_some()
            && let Some(cooking) = cooking
        {
            recipe.cooking.time = Some(cooking.max(1));
        }
        if let Some(slot) = result_count_slot(recipe.recipe_type)
            && let Some(count) = count
            && let Some(value) = recipe.slots.get_mut(&slot)
        {
            value.set_count(count.clamp(1, result_count_max(recipe.recipe_type)));
        }
        let brewing = recipe.brewing.get_or_insert_with(BrewingState::default);
        brewing.input_predicate = predicates[0].clone();
        brewing.reagent_predicate = predicates[1].clone();
        brewing.output_components = predicates[2].clone();
        self.schedule_save(cx);
        cx.notify();
    }

    /// Marks the project changed after a slot or option edit.
    pub(super) fn recipe_edited(&mut self, cx: &mut Context<'_, Self>) {
        self.schedule_save(cx);
        self.pending_sync = true;
        cx.notify();
    }

    fn schedule_save(&mut self, cx: &mut Context<'_, Self>) {
        if !matches!(self.persistence, Persistence::Ready) {
            return;
        }
        let Some(root) = self.root.clone() else {
            return;
        };
        let project = self.project.clone();
        let task = cx.background_spawn(async move {
            axlauncher_core::desktop::recipe_generator::save(&root, &project)
        });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            view.update(cx, |this, cx| this.save_finished(result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Recipe generator closed"));
        })
        .detach();
    }

    fn save_finished(
        &mut self,
        result: Result<(), axlauncher_core::desktop::recipe_generator::RecipeGeneratorError>,
        cx: &mut Context<'_, Self>,
    ) {
        if let Err(error) = result {
            self.error = Some(error.to_string());
            cx.notify();
        }
    }

    /// Creates a recipe with the first type available in the selected version.
    pub(super) fn new_recipe(&mut self, cx: &mut Context<'_, Self>) {
        let recipe_type = coerce_recipe_type_for_version(None, self.selected_version());
        let recipe = RecipeState::new(recipe_type);
        self.project.selected_recipe_id = recipe.id.clone();
        self.project.recipes.push(recipe);
        self.pending_sync = true;
        self.recipe_edited(cx);
    }

    /// Duplicates the selected recipe under a new id with automatic naming.
    pub(super) fn clone_recipe(&mut self, cx: &mut Context<'_, Self>) {
        let Some(source) = self.recipe().cloned() else {
            return;
        };
        let mut copy = source;
        copy.id = uuid::Uuid::new_v4().to_string();
        copy.name_mode = NameMode::Auto;
        copy.name.clear();
        self.project.selected_recipe_id = copy.id.clone();
        self.project.recipes.push(copy);
        self.pending_sync = true;
        self.recipe_edited(cx);
    }

    /// Removes the selected recipe, keeping at least one default recipe.
    pub(super) fn delete_recipe(&mut self, cx: &mut Context<'_, Self>) {
        let Some(index) = self
            .project
            .recipes
            .iter()
            .position(|recipe| recipe.id == self.project.selected_recipe_id)
        else {
            return;
        };
        if self.project.recipes.len() <= 1 {
            let recipe_type = coerce_recipe_type_for_version(None, self.selected_version());
            let recipe = RecipeState::new(recipe_type);
            self.project.selected_recipe_id = recipe.id.clone();
            self.project.recipes = vec![recipe];
        } else {
            self.project.recipes.remove(index);
            let next_index = index.saturating_sub(1).min(self.project.recipes.len() - 1);
            self.project.selected_recipe_id = self.project.recipes[next_index].id.clone();
        }
        self.pending_sync = true;
        self.recipe_edited(cx);
    }

    /// Selects a recipe by id.
    pub(super) fn select_recipe(&mut self, id: &str, cx: &mut Context<'_, Self>) {
        if self.project.selected_recipe_id == id {
            return;
        }
        self.project.selected_recipe_id = id.to_string();
        self.pending_sync = true;
        cx.notify();
    }

    /// Removes custom item or tag references from every recipe.
    fn remove_custom_references(&mut self, uid: &str) {
        for recipe in &mut self.project.recipes {
            recipe
                .slots
                .retain(|_, value| value.custom_uid() != Some(uid));
        }
    }

    /// Deletes a custom item and its references.
    pub(super) fn delete_custom_item(&mut self, uid: &str, cx: &mut Context<'_, Self>) {
        self.project.custom_items.retain(|item| item.uid != uid);
        self.remove_custom_references(uid);
        self.rebuild_context();
        self.pending_sync = true;
        self.recipe_edited(cx);
    }

    /// Deletes a custom tag and its references.
    pub(super) fn delete_custom_tag(&mut self, uid: &str, cx: &mut Context<'_, Self>) {
        self.project.custom_tags.retain(|tag| tag.uid != uid);
        self.remove_custom_references(uid);
        self.rebuild_context();
        self.pending_sync = true;
        self.recipe_edited(cx);
    }

    /// Parses custom tag lines into tag entries, prefixing `#` entries as tags.
    pub(super) fn parse_tag_values(source: &str) -> Vec<TagValue> {
        source
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| match line.strip_prefix('#') {
                Some(id) => TagValue {
                    kind: TagEntryKind::Tag,
                    id: id.trim().to_string(),
                },
                None => TagValue {
                    kind: TagEntryKind::Item,
                    id: line.to_string(),
                },
            })
            .collect()
    }

    /// Saves the custom item form, creating or updating the entry.
    pub(super) fn save_custom_item(&mut self, cx: &mut Context<'_, Self>) {
        let id = self
            .inputs
            .custom_item_id
            .read(cx)
            .value()
            .trim()
            .to_string();
        if id.is_empty() {
            self.error = Some(tr(cx, "recipe-generator.custom.invalid").to_string());
            cx.notify();
            return;
        }
        let name = self
            .inputs
            .custom_item_name
            .read(cx)
            .value()
            .trim()
            .to_string();
        let texture = self
            .inputs
            .custom_item_texture
            .read(cx)
            .value()
            .trim()
            .to_string();
        let name = if name.is_empty() { id.clone() } else { name };
        let editing = self.editing_item.take().flatten();
        match editing.and_then(|uid| {
            self.project
                .custom_items
                .iter_mut()
                .find(|item| item.uid == uid)
        }) {
            Some(item) => {
                item.id = id;
                item.name = name;
                item.texture = texture;
            }
            None => self
                .project
                .custom_items
                .push(axlauncher_recipe::CustomItem {
                    uid: uuid::Uuid::new_v4().to_string(),
                    id,
                    name,
                    texture,
                    created_at: String::new(),
                }),
        }
        self.rebuild_context();
        self.pending_sync = true;
        self.recipe_edited(cx);
    }

    /// Saves the custom tag form, creating or updating the entry.
    pub(super) fn save_custom_tag(&mut self, cx: &mut Context<'_, Self>) {
        let id = self
            .inputs
            .custom_tag_id
            .read(cx)
            .value()
            .trim()
            .to_string();
        if id.is_empty() {
            self.error = Some(tr(cx, "recipe-generator.custom.invalid-tag").to_string());
            cx.notify();
            return;
        }
        let values = Self::parse_tag_values(&self.inputs.custom_tag_values.read(cx).value());
        let editing = self.editing_tag.take().flatten();
        match editing.and_then(|uid| {
            self.project
                .custom_tags
                .iter_mut()
                .find(|tag| tag.uid == uid)
        }) {
            Some(tag) => {
                tag.id = id;
                tag.values = values;
            }
            None => self.project.custom_tags.push(CustomTag {
                uid: uuid::Uuid::new_v4().to_string(),
                id,
                values,
            }),
        }
        self.rebuild_context();
        self.pending_sync = true;
        self.recipe_edited(cx);
    }

    /// The localized label for a recipe type.
    pub(super) fn type_label(recipe_type: RecipeType, cx: &App) -> String {
        tr(cx, type_key(recipe_type)).to_string()
    }

    /// The localized label for a category value.
    pub(super) fn category_label(category: &str, cx: &App) -> String {
        if category.is_empty() {
            tr(cx, "recipe-generator.category.none").to_string()
        } else {
            tr(cx, category_key(category)).to_string()
        }
    }
}
