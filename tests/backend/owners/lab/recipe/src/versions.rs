// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_lab_minecraft::JavaVersionId;

fn version(name: &str) -> JavaVersionId {
    JavaVersionId::parse(name).unwrap()
}

#[test]
fn gates_recipe_group_option_by_type_and_version() {
    assert!(supports_recipe_group(version("1.20"), RecipeType::Crafting));
    assert!(supports_recipe_group(
        version("1.20"),
        RecipeType::Stonecutter
    ));
    assert!(!supports_recipe_group(
        version("26.1"),
        RecipeType::Stonecutter
    ));
    assert!(!supports_recipe_group(version("26.4"), RecipeType::Brewing));
    assert!(!supports_recipe_group(
        version("1.20"),
        RecipeType::SmithingTransform
    ));
}
