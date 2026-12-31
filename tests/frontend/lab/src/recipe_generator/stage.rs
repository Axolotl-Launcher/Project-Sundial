// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::drag::DropEffect;
use super::*;

#[test]
fn committing_a_drag_swap_updates_the_recipe_slots() -> gpui::Result<()> {
    let (app, mut window, view) = open_tool()?;
    window.update(|window, cx| {
        view.update(cx, |this, cx| {
            let recipe = this.recipe_mut().expect("default recipe");
            set_item(recipe, RecipeSlot::Crafting1, "minecraft:iron_ingot");
            set_item(recipe, RecipeSlot::Crafting2, "minecraft:stick");
            this.commit_effect(
                DropEffect::Swap {
                    from: RecipeSlot::Crafting1,
                    to: RecipeSlot::Crafting2,
                },
                cx,
            );
            let recipe = this.recipe().expect("recipe");
            assert_eq!(
                recipe.slots[&RecipeSlot::Crafting1],
                SlotValue::Item {
                    extra: std::collections::BTreeMap::new(),
                    id: "minecraft:stick".to_string(),
                    count: None,
                }
            );
            this.commit_effect(
                DropEffect::Delete {
                    from: RecipeSlot::Crafting2,
                },
                cx,
            );
            assert!(
                !this
                    .recipe()
                    .expect("recipe")
                    .slots
                    .contains_key(&RecipeSlot::Crafting2)
            );
        });
        window.draw(cx).clear(cx);
    });
    app.quit();
    Ok(())
}

#[test]
fn result_wheel_bounds_an_oversized_saved_count_and_still_allows_edits() -> gpui::Result<()> {
    use axlauncher_ui::{ScrollDelta, ScrollEvent, point, px, size};
    let (app, mut window, view) = open_tool()?;
    window.simulate_resize(size(px(1128.), px(720.)));
    window.update(|window, cx| {
        view.update(cx, |this, _| {
            let recipe = this.recipe_mut().unwrap();
            set_item(recipe, RecipeSlot::CraftingResult, "minecraft:ice");
            recipe
                .slots
                .get_mut(&RecipeSlot::CraftingResult)
                .unwrap()
                .set_count(u32::MAX);
        });
        window.draw(cx).clear(cx);
    });
    window.run_until_parked();
    let area = app.read(|cx| view.read(cx).stage.bounds);
    assert!(area.size.width > px(0.));
    let scale = f32::from(area.size.width) / axlauncher_recipe::RECIPE_IMAGE_WIDTH as f32;
    let position = area.origin + point(px(523. * scale), px(168. * scale));
    for (delta, count) in [(-1., 64), (1., 63)] {
        window.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Lines(point(0., delta)),
            ..Default::default()
        });
        window.run_until_parked();
        app.read(|cx| {
            let recipe = view.read(cx).recipe().unwrap();
            assert_eq!(
                recipe.slots[&RecipeSlot::CraftingResult].count(),
                Some(count)
            );
        });
    }
    app.quit();
    Ok(())
}
