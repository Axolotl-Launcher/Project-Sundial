// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::MouseDownEvent;
use axlauncher_ui::{NotificationType, WindowExt, quiet_toast};

impl RecipeGenerator {
    pub(super) fn new_recipe(&mut self, cx: &mut Context<'_, Self>) {
        let recipe_type = coerce_recipe_type_for_version(None, self.selected_version());
        let recipe = RecipeState::new(recipe_type);
        self.project.selected_recipe_id = recipe.id.clone();
        self.project.recipes.push(recipe);
        self.stage.selected = None;
        self.pending_sync = true;
        self.recipe_edited(cx);
    }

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
        self.stage.selected = None;
        self.pending_sync = true;
        self.recipe_edited(cx);
    }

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
        self.stage.selected = None;
        self.pending_sync = true;
        self.recipe_edited(cx);
    }

    pub(super) fn select_recipe(&mut self, id: &str, cx: &mut Context<'_, Self>) {
        if self.project.selected_recipe_id == id {
            return;
        }
        self.project.selected_recipe_id = id.to_string();
        self.keep_selection_in_history();
        self.stage.selected = None;
        self.pending_sync = true;
        cx.notify();
    }

    fn remove_custom_references(&mut self, uid: &str) {
        for recipe in &mut self.project.recipes {
            recipe
                .slots
                .retain(|_, value| value.custom_uid() != Some(uid));
        }
    }

    pub(super) fn delete_custom_item(&mut self, uid: &str, cx: &mut Context<'_, Self>) {
        self.project.custom_items.retain(|item| item.uid != uid);
        self.remove_custom_references(uid);
        self.rebuild_context();
        self.pending_sync = true;
        self.recipe_edited(cx);
    }

    pub(super) fn delete_custom_tag(&mut self, uid: &str, cx: &mut Context<'_, Self>) {
        self.project.custom_tags.retain(|tag| tag.uid != uid);
        self.remove_custom_references(uid);
        self.rebuild_context();
        self.pending_sync = true;
        self.recipe_edited(cx);
    }

    fn fail_custom_tag(&mut self, key: &'static str, cx: &mut Context<'_, Self>) {
        self.error = Some(tr(cx, key).to_string());
        cx.notify();
    }

    pub(super) fn parse_tag_values(source: &str) -> Vec<TagValue> {
        source
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| match line.strip_prefix('#') {
                Some(id) => TagValue {
                    extra: std::collections::BTreeMap::new(),
                    kind: TagEntryKind::Tag,
                    id: id.trim().to_string(),
                },
                None => TagValue {
                    extra: std::collections::BTreeMap::new(),
                    kind: TagEntryKind::Item,
                    id: line.to_string(),
                },
            })
            .collect()
    }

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
                    extra: std::collections::BTreeMap::new(),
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

    pub(super) fn save_custom_tag(&mut self, cx: &mut Context<'_, Self>) {
        let id = self
            .inputs
            .custom_tag_id
            .read(cx)
            .value()
            .trim()
            .to_string();
        let Some(canonical) = axlauncher_recipe::canonical_resource_id(&id) else {
            self.fail_custom_tag("recipe-generator.custom.invalid-tag", cx);
            return;
        };
        let values = Self::parse_tag_values(&self.inputs.custom_tag_values.read(cx).value());
        let valid_entries = values
            .iter()
            .all(|entry| axlauncher_recipe::canonical_resource_id(&entry.id).is_some());
        if !valid_entries {
            self.fail_custom_tag("recipe-generator.custom.invalid-entry", cx);
            return;
        }
        let editing_uid = self.editing_tag.clone().flatten();
        let taken = self.project.custom_tags.iter().any(|tag| {
            editing_uid.as_deref() != Some(tag.uid.as_str())
                && axlauncher_recipe::canonical_resource_id(&tag.id).as_deref()
                    == Some(canonical.as_str())
        });
        if taken {
            self.fail_custom_tag("recipe-generator.custom.duplicate-tag", cx);
            return;
        }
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
                extra: std::collections::BTreeMap::new(),
                uid: uuid::Uuid::new_v4().to_string(),
                id,
                values,
            }),
        }
        self.rebuild_context();
        self.pending_sync = true;
        self.recipe_edited(cx);
    }

    pub(super) fn palette_down(
        &mut self,
        value: SlotValue,
        event: &MouseDownEvent,
        cx: &mut Context<'_, Self>,
    ) {
        self.stage
            .begin_press(stage::PressSource::Palette(value), event.position);
        cx.notify();
    }

    fn palette_slot_accepts(&self, slot: RecipeSlot, value: &SlotValue) -> bool {
        let Some(recipe) = self.recipe() else {
            return false;
        };
        drag::is_editable(recipe, slot)
            || (!value.is_tag() && drag::is_result(recipe.recipe_type, slot))
    }

    fn place_in_slot(&mut self, slot: RecipeSlot, value: SlotValue, cx: &mut Context<'_, Self>) {
        if let Some(recipe) = self.recipe_mut() {
            recipe.slots.insert(slot, value);
        }
        self.stage.selected = None;
        self.recipe_edited(cx);
    }

    pub(super) fn place_from_palette(
        &mut self,
        value: SlotValue,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.stage.take_suppressed_click() {
            return;
        }
        let selected = self
            .selected_slot()
            .filter(|slot| self.palette_slot_accepts(*slot, &value));
        if let Some(slot) = selected {
            self.place_in_slot(slot, value, cx);
            return;
        }
        let Some(recipe) = self.recipe_mut() else {
            return;
        };
        let slot = auto_place_slots(recipe)
            .into_iter()
            .find(|slot| !recipe.slots.contains_key(slot));
        match slot {
            Some(slot) => {
                recipe.slots.insert(slot, value);
                self.recipe_edited(cx);
            }
            None => {
                window.push_notification(
                    quiet_toast(
                        NotificationType::Info,
                        tr(cx, "recipe-generator.grid-full").to_string(),
                        cx,
                    ),
                    cx,
                );
            }
        }
    }
}

fn auto_place_slots(recipe: &axlauncher_recipe::RecipeState) -> Vec<RecipeSlot> {
    match recipe.recipe_type {
        RecipeType::Crafting => [
            RecipeSlot::Crafting1,
            RecipeSlot::Crafting2,
            RecipeSlot::Crafting3,
            RecipeSlot::Crafting4,
            RecipeSlot::Crafting5,
            RecipeSlot::Crafting6,
            RecipeSlot::Crafting7,
            RecipeSlot::Crafting8,
            RecipeSlot::Crafting9,
        ]
        .into_iter()
        .filter(|slot| !drag::is_disabled(recipe, *slot))
        .collect(),
        RecipeType::Smelting
        | RecipeType::Blasting
        | RecipeType::Smoking
        | RecipeType::CampfireCooking => vec![RecipeSlot::CookingIngredient],
        RecipeType::Brewing => vec![RecipeSlot::BrewingInput, RecipeSlot::BrewingReagent],
        RecipeType::Stonecutter => vec![RecipeSlot::StonecutterIngredient],
        RecipeType::Smithing | RecipeType::SmithingTrim | RecipeType::SmithingTransform => vec![
            RecipeSlot::SmithingTemplate,
            RecipeSlot::SmithingBase,
            RecipeSlot::SmithingAddition,
        ],
    }
}
