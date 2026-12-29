// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Recipe actions and custom resource management.

use super::*;

impl RecipeGenerator {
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
