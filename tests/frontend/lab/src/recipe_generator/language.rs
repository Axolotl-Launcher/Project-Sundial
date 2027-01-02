// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn recipe_result_titles_follow_the_locale_without_renaming_the_file() -> gpui::Result<()> {
    let directory = tempfile::tempdir()?;
    let root: DataRoot = axlauncher_storage::DataDir::isolated(directory.path())?.into();
    let (app, mut window, view) = open_tool()?;
    window.update(|_, cx| view.update(cx, |this, cx| this.open(Some(root), cx)));
    window.run_until_parked();
    window.update(|_, cx| {
        view.update(cx, |this, _| {
            set_item(
                this.recipe_mut().unwrap(),
                RecipeSlot::CraftingResult,
                "minecraft:iron_shovel",
            );
        });
    });
    for (locale, title) in [("zh-CN", "铁锹"), ("en-US", "Iron Shovel")] {
        window.update(|window, cx| apply_locale(&view, locale, window, cx));
        window.run_until_parked();
        app.read(|cx| {
            let name = view.read(cx).naming().unwrap();
            let freezing = view.read(cx).potion_label("minecraft:long_freezing", cx);
            assert_eq!(
                freezing,
                if locale == "zh-CN" {
                    "冰冻药水（延长）"
                } else {
                    "Potion of Freezing (Extended)"
                }
            );
            assert_eq!(name.sidebar_title, title);
            assert_eq!(name.resolved_name, "iron_shovel");
        });
    }
    app.quit();
    Ok(())
}

#[test]
fn recipe_language_switch_updates_picker_titles_but_keeps_the_search_and_selection()
-> gpui::Result<()> {
    let (app, mut window, view) = open_tool()?;
    window.update(|window, cx| {
        let search = view.read(cx).inputs.search.clone();
        set_input(&search, "diamond", window, cx);
    });
    for locale in ["zh-CN", "en-US"] {
        window.update(|window, cx| apply_locale(&view, locale, window, cx));
        window.run_until_parked();
        window.update(|window, cx| check_localized_controls(&view, window, cx));
    }
    app.quit();
    Ok(())
}

fn apply_locale(
    view: &Entity<RecipeGenerator>,
    locale: &'static str,
    window: &mut Window,
    cx: &mut App,
) {
    set_interface_locale(locale, cx);
    view.update(cx, |this, cx| this.refresh_language(window, cx));
}

fn check_localized_controls(view: &Entity<RecipeGenerator>, window: &mut Window, cx: &mut App) {
    window.draw(cx).clear(cx);
    let tool = view.read(cx);
    let search = tool.inputs.search.read(cx);
    assert_eq!(search.value().as_ref(), "diamond");
    assert_eq!(
        search.presentation().placeholder().as_ref(),
        tr(cx, "recipe-generator.search-placeholder")
    );
    assert_eq!(
        tool.name_mode.read(cx).selected_value(),
        Some(&NameMode::Auto)
    );
    let id = gpui::ElementId::from("recipe-name-mode");
    let title = tr(cx, "recipe-generator.name-mode.auto");
    assert!(
        axlauncher_ui::accessibility_snapshots(window)
            .iter()
            .any(|node| node.path().last() == Some(&id) && node.value() == Some(title))
    );
}

#[test]
fn version_switch_keeps_the_recipe_but_blocks_unavailable_items_and_potions() -> gpui::Result<()> {
    let directory = tempfile::tempdir()?;
    let root: DataRoot = axlauncher_storage::DataDir::isolated(directory.path())?.into();
    let (app, mut window, view) = open_tool()?;
    window.update(|_, cx| view.update(cx, |this, cx| this.open(Some(root), cx)));
    window.run_until_parked();
    let original = window.update(|_, cx| {
        view.update(cx, |this, _| {
            let recipe = this.recipe_mut().unwrap();
            set_item(recipe, RecipeSlot::Crafting1, "minecraft:ice_ball");
            set_item(recipe, RecipeSlot::CraftingResult, "minecraft:ice");
            recipe.slots.clone()
        })
    });
    for target in [
        JavaVersionId::V26p4,
        JavaVersionId::V26p3,
        JavaVersionId::V26p4,
    ] {
        window.update(|_, cx| view.update(cx, |this, cx| switch_version(this, target, cx)));
        window.run_until_parked();
        app.read(|cx| {
            let tool = view.read(cx);
            let supported = target == JavaVersionId::V26p4;
            assert!(tool.version_ready());
            assert_eq!(tool.recipe().unwrap().slots, original);
            assert_eq!(tool.can_save_json(), supported);
            assert_eq!(tool.all_valid(), supported);
            assert_eq!(
                tool.potions.iter().any(|id| id == "minecraft:freezing"),
                supported
            );
            assert_eq!(tool.context.item("minecraft:ice_ball").is_some(), supported);
            let icon = tool
                .potion_items
                .iter()
                .find(|row| row.potion == "minecraft:freezing")
                .and_then(|row| row.texture.as_ref())
                .and_then(|key| tool.icons.pixels(key));
            assert_eq!(icon.is_some(), supported);
        });
    }
    app.quit();
    Ok(())
}

#[test]
fn version_switch_keeps_an_unavailable_recipe_type_intact() -> gpui::Result<()> {
    let directory = tempfile::tempdir()?;
    let root: DataRoot = axlauncher_storage::DataDir::isolated(directory.path())?.into();
    let (app, mut window, view) = open_tool()?;
    window.update(|_, cx| view.update(cx, |this, cx| this.open(Some(root), cx)));
    window.run_until_parked();
    let original = window.update(|_, cx| {
        view.update(cx, |this, _| {
            let recipe = this.recipe_mut().unwrap();
            recipe.recipe_type = RecipeType::Brewing;
            recipe.slots.clear();
            set_item(recipe, RecipeSlot::BrewingInput, "minecraft:potion");
            set_item(recipe, RecipeSlot::BrewingReagent, "minecraft:nether_wart");
            set_item(recipe, RecipeSlot::BrewingResult, "minecraft:potion");
            recipe.slots.clone()
        })
    });
    for target in [
        JavaVersionId::V26p4,
        JavaVersionId::V1p20,
        JavaVersionId::V26p4,
    ] {
        window.update(|_, cx| view.update(cx, |this, cx| switch_version(this, target, cx)));
        window.run_until_parked();
        app.read(|cx| {
            let tool = view.read(cx);
            let supported = target == JavaVersionId::V26p4;
            let recipe = tool.recipe().unwrap();
            assert_eq!(recipe.recipe_type, RecipeType::Brewing);
            assert_eq!(recipe.slots, original);
            assert_eq!(tool.can_save_json(), supported);
            let selected = tool.recipe_type.read(cx).selected_value().copied();
            assert_eq!(selected, supported.then_some(RecipeType::Brewing));
        });
    }
    app.quit();
    Ok(())
}

#[test]
fn stale_slots_from_other_types_do_not_block_validation() -> gpui::Result<()> {
    let directory = tempfile::tempdir()?;
    let root: DataRoot = axlauncher_storage::DataDir::isolated(directory.path())?.into();
    let (app, mut window, view) = open_tool()?;
    window.update(|_, cx| view.update(cx, |this, cx| this.open(Some(root), cx)));
    window.run_until_parked();
    window.update(|_, cx| {
        view.update(cx, |this, cx| {
            let recipe = this.recipe_mut().unwrap();
            set_item(recipe, RecipeSlot::Crafting1, "minecraft:stick");
            set_item(recipe, RecipeSlot::CraftingResult, "minecraft:stick");
            set_item(recipe, RecipeSlot::BrewingResult, "missing:missing");
            switch_version(this, JavaVersionId::V26p4, cx);
        });
    });
    window.run_until_parked();
    app.read(|cx| {
        let tool = view.read(cx);
        assert!(tool.version_ready());
        assert!(tool.issues().is_empty());
        assert!(tool.can_save_json());
    });
    app.quit();
    Ok(())
}

fn switch_version(
    tool: &mut RecipeGenerator,
    target: JavaVersionId,
    cx: &mut Context<'_, RecipeGenerator>,
) {
    switch_project_version(&mut tool.project, target);
    tool.load_resources(cx);
    if !tool.version_ready() {
        assert!(!tool.can_save_json());
        assert!(!tool.all_valid());
    }
}
