// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_recipe::{CraftingOptions, RecipeState, RecipeType};

fn item(id: &str) -> SlotValue {
    SlotValue::Item {
        extra: std::collections::BTreeMap::new(),
        id: id.to_string(),
        count: None,
    }
}

fn crafting() -> RecipeState {
    RecipeState::new(RecipeType::Crafting)
}

fn filled(mut recipe: RecipeState, entries: &[(RecipeSlot, SlotValue)]) -> RecipeState {
    for (slot, value) in entries {
        recipe.slots.insert(*slot, value.clone());
    }
    recipe
}

#[test]
fn moving_into_an_empty_slot_clears_the_source() {
    let mut recipe = filled(
        crafting(),
        &[(RecipeSlot::Crafting1, item("minecraft:stick"))],
    );
    let target = hover_target(&recipe, true, Some(RecipeSlot::Crafting5));
    assert_eq!(target, DropTarget::Slot(RecipeSlot::Crafting5));
    let effect = effect_for(&recipe, &DragSource::Slot(RecipeSlot::Crafting1), target);
    assert_eq!(
        effect,
        DropEffect::Move {
            from: RecipeSlot::Crafting1,
            to: RecipeSlot::Crafting5
        }
    );
    assert_eq!(
        hover_kind(&recipe, &DragSource::Slot(RecipeSlot::Crafting1), target),
        HoverKind::Move
    );
    apply_effect(&mut recipe, &effect);
    assert!(!recipe.slots.contains_key(&RecipeSlot::Crafting1));
    assert_eq!(
        recipe.slots[&RecipeSlot::Crafting5],
        item("minecraft:stick")
    );
}

#[test]
fn dropping_onto_an_occupied_slot_swaps_both_values() {
    let mut recipe = filled(
        crafting(),
        &[
            (RecipeSlot::Crafting1, item("minecraft:iron_ingot")),
            (RecipeSlot::Crafting2, item("minecraft:stick")),
        ],
    );
    let target = hover_target(&recipe, true, Some(RecipeSlot::Crafting2));
    let effect = effect_for(&recipe, &DragSource::Slot(RecipeSlot::Crafting1), target);
    assert_eq!(
        effect,
        DropEffect::Swap {
            from: RecipeSlot::Crafting1,
            to: RecipeSlot::Crafting2
        }
    );
    apply_effect(&mut recipe, &effect);
    assert_eq!(
        recipe.slots[&RecipeSlot::Crafting1],
        item("minecraft:stick")
    );
    assert_eq!(
        recipe.slots[&RecipeSlot::Crafting2],
        item("minecraft:iron_ingot")
    );
}

#[test]
fn dropping_the_same_slot_back_is_a_no_op() {
    let recipe = filled(
        crafting(),
        &[(RecipeSlot::Crafting1, item("minecraft:stick"))],
    );
    let target = hover_target(&recipe, true, Some(RecipeSlot::Crafting1));
    assert_eq!(
        effect_for(&recipe, &DragSource::Slot(RecipeSlot::Crafting1), target),
        DropEffect::None
    );
    assert_eq!(
        hover_kind(&recipe, &DragSource::Slot(RecipeSlot::Crafting1), target),
        HoverKind::Blocked
    );
}

#[test]
fn gaps_inside_the_stage_are_neutral_and_never_delete() {
    let recipe = filled(
        crafting(),
        &[(RecipeSlot::Crafting1, item("minecraft:stick"))],
    );
    let target = hover_target(&recipe, true, None);
    assert_eq!(target, DropTarget::Void);
    assert_eq!(
        effect_for(&recipe, &DragSource::Slot(RecipeSlot::Crafting1), target),
        DropEffect::None
    );
    assert_eq!(
        hover_kind(&recipe, &DragSource::Slot(RecipeSlot::Crafting1), target),
        HoverKind::Blocked
    );
}

#[test]
fn leaving_the_stage_deletes_the_dragged_value() {
    let mut recipe = filled(
        crafting(),
        &[(RecipeSlot::Crafting1, item("minecraft:stick"))],
    );
    let target = hover_target(&recipe, false, None);
    assert_eq!(target, DropTarget::Delete);
    let effect = effect_for(&recipe, &DragSource::Slot(RecipeSlot::Crafting1), target);
    assert_eq!(
        effect,
        DropEffect::Delete {
            from: RecipeSlot::Crafting1
        }
    );
    assert_eq!(
        hover_kind(&recipe, &DragSource::Slot(RecipeSlot::Crafting1), target),
        HoverKind::Delete
    );
    apply_effect(&mut recipe, &effect);
    assert!(recipe.slots.is_empty());
}

#[test]
fn disabled_two_by_two_cells_reject_drops() {
    let mut recipe = crafting();
    recipe.crafting = CraftingOptions {
        two_by_two: true,
        ..CraftingOptions::default()
    };
    recipe
        .slots
        .insert(RecipeSlot::Crafting1, item("minecraft:oak_planks"));
    let target = hover_target(&recipe, true, Some(RecipeSlot::Crafting3));
    assert_eq!(target, DropTarget::Invalid);
    assert_eq!(
        effect_for(&recipe, &DragSource::Slot(RecipeSlot::Crafting1), target),
        DropEffect::None
    );
}

#[test]
fn result_slots_only_accept_copied_items() {
    let mut recipe = filled(
        crafting(),
        &[(RecipeSlot::Crafting1, item("minecraft:stick"))],
    );
    let target = hover_target(&recipe, true, Some(RecipeSlot::CraftingResult));
    assert_eq!(target, DropTarget::Result(RecipeSlot::CraftingResult));
    let effect = effect_for(&recipe, &DragSource::Slot(RecipeSlot::Crafting1), target);
    assert_eq!(
        effect,
        DropEffect::Copy {
            value: item("minecraft:stick"),
            to: RecipeSlot::CraftingResult
        }
    );
    apply_effect(&mut recipe, &effect);
    assert_eq!(
        recipe.slots[&RecipeSlot::Crafting1],
        item("minecraft:stick")
    );
    assert_eq!(
        recipe.slots[&RecipeSlot::CraftingResult],
        item("minecraft:stick")
    );

    let tag = SlotValue::VanillaTag {
        extra: std::collections::BTreeMap::new(),
        id: "minecraft:planks".to_string(),
    };
    let tag_recipe = filled(crafting(), &[(RecipeSlot::Crafting2, tag)]);
    let target = hover_target(&tag_recipe, true, Some(RecipeSlot::CraftingResult));
    assert_eq!(
        effect_for(
            &tag_recipe,
            &DragSource::Slot(RecipeSlot::Crafting2),
            target
        ),
        DropEffect::None
    );
}

#[test]
fn trim_layouts_swap_through_the_shared_base_box() {
    let mut recipe = RecipeState::new(RecipeType::SmithingTrim);
    recipe
        .slots
        .insert(RecipeSlot::SmithingBase, item("minecraft:diamond_sword"));
    recipe
        .slots
        .insert(RecipeSlot::SmithingAddition, item("minecraft:diamond"));
    let target = hover_target(&recipe, true, Some(RecipeSlot::SmithingResult));
    assert_eq!(target, DropTarget::Slot(RecipeSlot::SmithingBase));
    assert_eq!(
        effect_for(
            &recipe,
            &DragSource::Slot(RecipeSlot::SmithingAddition),
            target
        ),
        DropEffect::Swap {
            from: RecipeSlot::SmithingAddition,
            to: RecipeSlot::SmithingBase
        }
    );
}

#[test]
fn counts_travel_with_swapped_values() {
    let mut recipe = filled(
        crafting(),
        &[
            (
                RecipeSlot::Crafting1,
                SlotValue::Item {
                    extra: std::collections::BTreeMap::new(),
                    id: "minecraft:iron_ingot".to_string(),
                    count: Some(3),
                },
            ),
            (
                RecipeSlot::Crafting2,
                SlotValue::Item {
                    extra: std::collections::BTreeMap::new(),
                    id: "minecraft:stick".to_string(),
                    count: Some(7),
                },
            ),
        ],
    );
    let target = hover_target(&recipe, true, Some(RecipeSlot::Crafting2));
    let effect = effect_for(&recipe, &DragSource::Slot(RecipeSlot::Crafting1), target);
    apply_effect(&mut recipe, &effect);
    assert_eq!(
        recipe.slots[&RecipeSlot::Crafting1],
        SlotValue::Item {
            extra: std::collections::BTreeMap::new(),
            id: "minecraft:stick".to_string(),
            count: Some(7)
        }
    );
    assert_eq!(
        recipe.slots[&RecipeSlot::Crafting2],
        SlotValue::Item {
            extra: std::collections::BTreeMap::new(),
            id: "minecraft:iron_ingot".to_string(),
            count: Some(3)
        }
    );
}

#[test]
fn palette_items_place_into_occupied_empty_and_result_slots() {
    let recipe = filled(
        crafting(),
        &[(RecipeSlot::Crafting1, item("minecraft:stick"))],
    );
    let source = DragSource::Palette(item("minecraft:oak_planks"));
    for slot in [RecipeSlot::Crafting1, RecipeSlot::Crafting2] {
        let target = hover_target(&recipe, true, Some(slot));
        assert_eq!(
            effect_for(&recipe, &source, target),
            DropEffect::Copy {
                value: item("minecraft:oak_planks"),
                to: slot
            }
        );
    }
    let target = hover_target(&recipe, true, Some(RecipeSlot::CraftingResult));
    let effect = effect_for(&recipe, &source, target);
    assert_eq!(
        effect,
        DropEffect::Copy {
            value: item("minecraft:oak_planks"),
            to: RecipeSlot::CraftingResult
        }
    );
    let mut placed = recipe;
    apply_effect(&mut placed, &effect);
    assert_eq!(
        placed.slots[&RecipeSlot::CraftingResult],
        item("minecraft:oak_planks")
    );
    assert_eq!(
        placed.slots[&RecipeSlot::Crafting1],
        item("minecraft:stick")
    );
}

#[test]
fn palette_drops_never_delete_and_tags_never_become_results() {
    let recipe = crafting();
    let tag = DragSource::Palette(SlotValue::VanillaTag {
        extra: std::collections::BTreeMap::new(),
        id: "minecraft:planks".to_string(),
    });
    let result = hover_target(&recipe, true, Some(RecipeSlot::CraftingResult));
    assert_eq!(effect_for(&recipe, &tag, result), DropEffect::None);
    let outside = hover_target(&recipe, false, None);
    assert_eq!(effect_for(&recipe, &tag, outside), DropEffect::None);
    let gap = hover_target(&recipe, true, None);
    assert_eq!(effect_for(&recipe, &tag, gap), DropEffect::None);
    let item_source = DragSource::Palette(item("minecraft:stick"));
    assert_eq!(effect_for(&recipe, &item_source, outside), DropEffect::None);
}

#[test]
fn result_slots_move_into_empty_slots_and_delete_outside_the_stage() {
    let base = filled(
        crafting(),
        &[
            (RecipeSlot::Crafting1, item("minecraft:stick")),
            (RecipeSlot::CraftingResult, item("minecraft:oak_planks")),
        ],
    );
    let source = DragSource::Slot(RecipeSlot::CraftingResult);
    let empty = hover_target(&base, true, Some(RecipeSlot::Crafting2));
    let effect = effect_for(&base, &source, empty);
    assert_eq!(
        effect,
        DropEffect::Move {
            from: RecipeSlot::CraftingResult,
            to: RecipeSlot::Crafting2
        }
    );
    let mut moved = base.clone();
    apply_effect(&mut moved, &effect);
    assert!(!moved.slots.contains_key(&RecipeSlot::CraftingResult));
    assert_eq!(
        moved.slots[&RecipeSlot::Crafting2],
        item("minecraft:oak_planks")
    );
    let occupied = hover_target(&base, true, Some(RecipeSlot::Crafting1));
    assert_eq!(effect_for(&base, &source, occupied), DropEffect::None);
    let result = hover_target(&base, true, Some(RecipeSlot::CraftingResult));
    assert_eq!(effect_for(&base, &source, result), DropEffect::None);
    let outside = hover_target(&base, false, None);
    assert_eq!(
        effect_for(&base, &source, outside),
        DropEffect::Delete {
            from: RecipeSlot::CraftingResult
        }
    );
}
