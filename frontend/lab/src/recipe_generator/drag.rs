// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Drag state for moving, swapping and deleting filled recipe slots.
//!
//! The state machine is pure: the stage feeds it the slot under the pointer
//! and commits the returned [`DropEffect`] to the selected recipe on release.

use axlauncher_recipe::{
    RecipeSlot, RecipeState, RecipeType, SlotValue, layout_target_slot, result_slots_for_type,
};

/// Pointer travel, in logical pixels, before a press becomes a drag.
pub const DRAG_THRESHOLD: f32 = 4.;

/// The crafting cells a 2x2 grid leaves disabled.
const TWO_BY_TWO_DISABLED: [RecipeSlot; 5] = [
    RecipeSlot::Crafting3,
    RecipeSlot::Crafting6,
    RecipeSlot::Crafting7,
    RecipeSlot::Crafting8,
    RecipeSlot::Crafting9,
];

/// Where a drag started: a filled editable slot lifted from the stage.
#[derive(Clone, Debug, PartialEq)]
pub enum DragSource {
    Slot(RecipeSlot),
}

/// What sits under the pointer while dragging.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropTarget {
    /// An editable slot inside the stage.
    Slot(RecipeSlot),
    /// A result slot, which only accepts a copied item.
    Result(RecipeSlot),
    /// The pointer left the stage.
    Delete,
    /// A disabled cell or a slot that cannot accept this drag.
    Invalid,
    /// The pointer is inside the stage but between slot boxes.
    Void,
}

/// The committed effect of a drop.
#[derive(Clone, Debug, PartialEq)]
pub enum DropEffect {
    Move { from: RecipeSlot, to: RecipeSlot },
    Swap { from: RecipeSlot, to: RecipeSlot },
    Delete { from: RecipeSlot },
    Copy { value: SlotValue, to: RecipeSlot },
    None,
}

/// Whether a crafting cell is disabled by the 2x2 grid.
pub fn is_disabled(recipe: &RecipeState, slot: RecipeSlot) -> bool {
    recipe.recipe_type == RecipeType::Crafting
        && recipe.crafting.two_by_two
        && TWO_BY_TWO_DISABLED.contains(&slot)
}

/// Whether a slot is a result slot for the recipe type.
pub fn is_result(recipe_type: RecipeType, slot: RecipeSlot) -> bool {
    result_slots_for_type(recipe_type).contains(&slot)
}

/// Whether a slot may hold a dragged value: editable, not a result and not disabled.
pub fn is_editable(recipe: &RecipeState, slot: RecipeSlot) -> bool {
    !is_result(recipe.recipe_type, slot) && !is_disabled(recipe, slot)
}

/// The target for a pointer with the given stage membership and hovered layout slot.
///
/// Only leaving the stage deletes; gaps between slot boxes stay neutral so
/// dragging across the grid lines never removes a value.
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

/// The effect a drop commits, given the drag source and the hovered target.
pub fn effect_for(recipe: &RecipeState, source: &DragSource, target: DropTarget) -> DropEffect {
    let DragSource::Slot(from) = source;
    effect_for_slot(recipe, *from, target)
}

/// Applies a committed effect to the recipe's slots.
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

/// What the stage shows for the hovered target, so the ghost and highlight agree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoverKind {
    /// The target is empty and the slot will move there.
    Move,
    /// The target is occupied and the two values will swap.
    Swap,
    /// The value will be copied into a result slot.
    Copy,
    /// Releasing deletes the dragged value.
    Delete,
    /// Releasing does nothing.
    Blocked,
}

/// Classifies the current hover for rendering.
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
