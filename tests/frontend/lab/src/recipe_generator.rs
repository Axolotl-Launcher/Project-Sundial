// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_recipe::{RecipeSlot, RecipeType, SlotValue};
use axlauncher_ui::{Palette, WindowOptions, kit, set_interface_locale};
use gpui::{TestAppContext, VisualTestContext};

use super::drag::DropEffect;
use super::*;

fn open_tool() -> gpui::Result<(TestAppContext, VisualTestContext, Entity<RecipeGenerator>)> {
    let app = TestAppContext::single();
    let (handle, view) = axlauncher_ui::test_window!(&app, |cx| {
        kit::init(cx);
        Palette::Dark.install(cx);
        set_interface_locale("en-US", cx);
        cx.set_reduce_motion(true);
        kit::open_window(WindowOptions::default(), cx, |window, cx| {
            cx.new(|cx| RecipeGenerator::new(window, cx))
        })
    })?;
    let window = VisualTestContext::from_window(handle, &app);
    Ok((app, window, view))
}

#[test]
fn opens_with_a_default_crafting_recipe() -> gpui::Result<()> {
    let (app, mut window, view) = open_tool()?;
    window.update(|window, cx| {
        window.draw(cx).clear(cx);
    });
    app.read(|cx| {
        let view = view.read(cx);
        assert_eq!(view.project.recipes.len(), 1);
        let recipe = view.recipe().expect("default recipe");
        assert_eq!(recipe.recipe_type, RecipeType::Crafting);
        assert!(view.palette_items.is_empty());
    });
    app.quit();
    Ok(())
}

#[test]
fn recipe_actions_keep_at_least_one_recipe() -> gpui::Result<()> {
    let (app, mut window, view) = open_tool()?;
    window.update(|window, cx| {
        view.update(cx, |this, cx| {
            this.new_recipe(cx);
            assert_eq!(this.project.recipes.len(), 2);
            this.clone_recipe(cx);
            assert_eq!(this.project.recipes.len(), 3);
            this.delete_recipe(cx);
            this.delete_recipe(cx);
            assert_eq!(this.project.recipes.len(), 1);
        });
        window.draw(cx).clear(cx);
    });
    app.quit();
    Ok(())
}

#[test]
fn committing_a_drag_swap_updates_the_recipe_slots() -> gpui::Result<()> {
    let (app, mut window, view) = open_tool()?;
    window.update(|window, cx| {
        view.update(cx, |this, cx| {
            let recipe = this.recipe_mut().expect("default recipe");
            recipe.slots.insert(
                RecipeSlot::Crafting1,
                SlotValue::Item {
                    id: "minecraft:iron_ingot".to_string(),
                    count: None,
                },
            );
            recipe.slots.insert(
                RecipeSlot::Crafting2,
                SlotValue::Item {
                    id: "minecraft:stick".to_string(),
                    count: None,
                },
            );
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
