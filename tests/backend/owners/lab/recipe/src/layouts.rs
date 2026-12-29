// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn every_recipe_type_has_a_layout_with_a_background() {
    for recipe_type in crate::ALL_RECIPE_TYPES {
        let layout = get_recipe_layout(recipe_type);
        assert!(!layout.image.is_empty());
        assert!(!layout.slots.is_empty());
    }
}

#[test]
fn hit_testing_finds_the_slot_under_a_background_point() {
    assert_eq!(
        hit_slot(RecipeType::Crafting, 120., 70.),
        Some(RecipeSlot::Crafting1)
    );
    assert_eq!(
        hit_slot(RecipeType::Crafting, 520., 160.),
        Some(RecipeSlot::CraftingResult)
    );
    assert_eq!(hit_slot(RecipeType::Crafting, 5., 5.), None);
    assert_eq!(
        hit_slot(RecipeType::SmithingTrim, 400., 200.),
        Some(RecipeSlot::SmithingResult)
    );
}

#[test]
fn trim_layouts_edit_the_base_item_from_the_result_box() {
    assert_eq!(
        layout_target_slot(RecipeType::SmithingTrim, RecipeSlot::SmithingResult),
        RecipeSlot::SmithingBase
    );
    assert_eq!(
        layout_target_slot(RecipeType::SmithingTrim, RecipeSlot::SmithingTemplate),
        RecipeSlot::SmithingTemplate
    );
}
