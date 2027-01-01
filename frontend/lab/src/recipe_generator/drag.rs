// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_recipe::{
    RecipeSlot, RecipeState, RecipeType, SlotValue, layout_target_slot, result_slots_for_type,
};

pub const DRAG_THRESHOLD: f32 = 4.;

const TWO_BY_TWO_DISABLED: [RecipeSlot; 5] = [
    RecipeSlot::Crafting3,
    RecipeSlot::Crafting6,
    RecipeSlot::Crafting7,
    RecipeSlot::Crafting8,
    RecipeSlot::Crafting9,
];

#[derive(Clone, Debug, PartialEq)]
pub enum DragSource {
    Slot(RecipeSlot),
    Palette(SlotValue),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropTarget {
    Slot(RecipeSlot),
    Result(RecipeSlot),
    Delete,
    Invalid,
    Void,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DropEffect {
    Move { from: RecipeSlot, to: RecipeSlot },
    Swap { from: RecipeSlot, to: RecipeSlot },
    Delete { from: RecipeSlot },
    Copy { value: SlotValue, to: RecipeSlot },
    None,
}

pub fn is_disabled(recipe: &RecipeState, slot: RecipeSlot) -> bool {
    recipe.recipe_type == RecipeType::Crafting
        && recipe.crafting.two_by_two
        && TWO_BY_TWO_DISABLED.contains(&slot)
}

pub fn is_result(recipe_type: RecipeType, slot: RecipeSlot) -> bool {
    result_slots_for_type(recipe_type).contains(&slot)
}

pub fn is_editable(recipe: &RecipeState, slot: RecipeSlot) -> bool {
    !is_result(recipe.recipe_type, slot) && !is_disabled(recipe, slot)
}

pub fn can_start_drag(recipe: &RecipeState, slot: RecipeSlot) -> bool {
    recipe.slots.contains_key(&slot)
        && !is_disabled(recipe, slot)
        && (is_editable(recipe, slot) || is_result(recipe.recipe_type, slot))
}

pub fn hover_target(
    recipe: &RecipeState,
    in_stage: bool,
    layout_slot: Option<RecipeSlot>,
) -> DropTarget {
    if !in_stage {
        return DropTarget::Delete;
    }
    let Some(layout_slot) = layout_slot else {
        return DropTarget::Void;
    };
    let slot = layout_target_slot(recipe.recipe_type, layout_slot);
    if is_disabled(recipe, slot) {
        return DropTarget::Invalid;
    }
    if is_result(recipe.recipe_type, slot) {
        return DropTarget::Result(slot);
    }
    DropTarget::Slot(slot)
}

fn effect_for_slot(recipe: &RecipeState, from: RecipeSlot, target: DropTarget) -> DropEffect {
    if is_result(recipe.recipe_type, from) {
        return match target {
            DropTarget::Slot(to) if is_editable(recipe, to) && !recipe.slots.contains_key(&to) => {
                DropEffect::Move { from, to }
            }
            DropTarget::Delete => DropEffect::Delete { from },
            _ => DropEffect::None,
        };
    }
    match target {
        DropTarget::Slot(to) => {
            if from == to || !is_editable(recipe, from) || !is_editable(recipe, to) {
                DropEffect::None
            } else if recipe.slots.contains_key(&to) {
                DropEffect::Swap { from, to }
            } else {
                DropEffect::Move { from, to }
            }
        }
        DropTarget::Result(to) => {
            let value = recipe.slots.get(&from).cloned();
            match value {
                Some(value) if !value.is_tag() => DropEffect::Copy { value, to },
                _ => DropEffect::None,
            }
        }
        DropTarget::Delete => DropEffect::Delete { from },
        DropTarget::Invalid | DropTarget::Void => DropEffect::None,
    }
}

fn effect_for_palette(recipe: &RecipeState, value: &SlotValue, target: DropTarget) -> DropEffect {
    match target {
        DropTarget::Slot(to) if is_editable(recipe, to) => DropEffect::Copy {
            value: value.clone(),
            to,
        },
        DropTarget::Result(to) if !value.is_tag() => DropEffect::Copy {
            value: value.clone(),
            to,
        },
        _ => DropEffect::None,
    }
}

pub fn effect_for(recipe: &RecipeState, source: &DragSource, target: DropTarget) -> DropEffect {
    match source {
        DragSource::Slot(from) => effect_for_slot(recipe, *from, target),
        DragSource::Palette(value) => effect_for_palette(recipe, value, target),
    }
}

pub fn apply_effect(recipe: &mut RecipeState, effect: &DropEffect) {
    match effect {
        DropEffect::Move { from, to } => {
            if let Some(value) = recipe.slots.remove(from) {
                recipe.slots.insert(*to, value);
            }
        }
        DropEffect::Swap { from, to } => {
            let from_value = recipe.slots.remove(from);
            let to_value = recipe.slots.remove(to);
            if let Some(value) = from_value {
                recipe.slots.insert(*to, value);
            }
            if let Some(value) = to_value {
                recipe.slots.insert(*from, value);
            }
        }
        DropEffect::Delete { from } => {
            recipe.slots.remove(from);
        }
        DropEffect::Copy { value, to } => {
            recipe.slots.insert(*to, value.clone());
        }
        DropEffect::None => {}
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoverKind {
    Move,
    Swap,
    Copy,
    Delete,
    Blocked,
}

pub fn hover_kind(recipe: &RecipeState, source: &DragSource, target: DropTarget) -> HoverKind {
    match effect_for(recipe, source, target) {
        DropEffect::Move { .. } => HoverKind::Move,
        DropEffect::Swap { .. } => HoverKind::Swap,
        DropEffect::Copy { .. } => HoverKind::Copy,
        DropEffect::Delete { .. } => HoverKind::Delete,
        DropEffect::None => HoverKind::Blocked,
    }
}

#[cfg(test)]
#[path = "../../../../tests/frontend/lab/src/recipe_generator/drag.rs"]
mod tests;
