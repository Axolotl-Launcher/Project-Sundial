// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn type_field(window: &mut VisualTestContext, field: &Entity<InputState>, value: &str) {
    window.update(|window, cx| {
        field.update(cx, |input, cx| {
            input.set_value(value, window, cx);
            cx.emit(InputEvent::Change);
        });
        window.draw(cx).clear(cx);
    });
}

#[test]
fn undo_and_redo_restore_slot_edits() -> gpui::Result<()> {
    let (app, mut window, view) = open_tool()?;
    window.update(|_, cx| {
        view.update(cx, |this, cx| {
            let recipe = this.recipe_mut().unwrap();
            set_item(recipe, RecipeSlot::Crafting1, "minecraft:stick");
            this.recipe_edited(cx);
            assert!(this.history.can_undo());
            this.undo(cx);
            assert!(
                !this
                    .recipe()
                    .unwrap()
                    .slots
                    .contains_key(&RecipeSlot::Crafting1)
            );
            assert!(!this.history.can_undo());
            assert!(this.history.can_redo());
            this.redo(cx);
            assert!(
                this.recipe()
                    .unwrap()
                    .slots
                    .contains_key(&RecipeSlot::Crafting1)
            );
        });
    });
    app.quit();
    Ok(())
}

#[test]
fn consecutive_field_edits_undo_as_one_step() -> gpui::Result<()> {
    let (app, mut window, view) = open_tool()?;
    let name = app.read(|cx| view.read(cx).inputs.name.clone());
    for value in ["a", "ab", "abc"] {
        type_field(&mut window, &name, value);
    }
    app.read(|cx| assert_eq!(view.read(cx).recipe().unwrap().name, "abc"));
    window.update(|_, cx| {
        view.update(cx, |this, cx| {
            this.undo(cx);
            assert_eq!(this.recipe().unwrap().name, "");
            assert!(!this.history.can_undo());
            this.redo(cx);
            assert_eq!(this.recipe().unwrap().name, "abc");
        });
    });
    app.quit();
    Ok(())
}

#[test]
fn undo_restores_deleted_recipes_and_the_selected_version() -> gpui::Result<()> {
    let (app, mut window, view) = open_tool()?;
    window.update(|_, cx| {
        view.update(cx, |this, cx| {
            this.clone_recipe(cx);
            assert_eq!(this.project.recipes.len(), 2);
            this.delete_recipe(cx);
            assert_eq!(this.project.recipes.len(), 1);
            switch_project_version(&mut this.project, JavaVersionId::V1p12);
            this.recipe_edited(cx);
            this.undo(cx);
            assert_eq!(this.selected_version(), JavaVersionId::V26p4);
            this.undo(cx);
            assert_eq!(this.project.recipes.len(), 2);
            this.undo(cx);
            assert_eq!(this.project.recipes.len(), 1);
            assert!(!this.history.can_undo());
        });
    });
    window.run_until_parked();
    app.quit();
    Ok(())
}
