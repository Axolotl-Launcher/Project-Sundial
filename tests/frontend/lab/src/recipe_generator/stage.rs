// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::super::drag::DropEffect;
use super::*;
use gpui::{MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent};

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

fn palette_item(id: &str) -> SlotValue {
    SlotValue::Item {
        extra: std::collections::BTreeMap::new(),
        id: id.to_string(),
        count: None,
    }
}

fn slot_position(
    app: &TestAppContext,
    view: &Entity<RecipeGenerator>,
    slot: RecipeSlot,
) -> gpui::Point<axlauncher_ui::Pixels> {
    use axlauncher_ui::{point, px};
    let area = app.read(|cx| view.read(cx).stage.bounds);
    let scale = f32::from(area.size.width) / axlauncher_recipe::RECIPE_IMAGE_WIDTH as f32;
    let layout = axlauncher_recipe::get_recipe_layout(RecipeType::Crafting);
    let slot_box = layout
        .slots
        .iter()
        .find(|(layout_slot, _)| {
            axlauncher_recipe::layout_target_slot(RecipeType::Crafting, *layout_slot) == slot
        })
        .map(|(_, slot_box)| *slot_box)
        .expect("crafting layout has a box for every slot");
    area.origin
        + point(
            px((slot_box.x1 + slot_box.x2) / 2. * scale),
            px((slot_box.y1 + slot_box.y2) / 2. * scale),
        )
}

#[test]
fn clicking_the_empty_result_slot_selects_it_and_a_palette_click_fills_it() -> gpui::Result<()> {
    use axlauncher_ui::{point, px, size};
    let (app, mut window, view) = open_tool()?;
    window.simulate_resize(size(px(1128.), px(720.)));
    window.update(|window, cx| window.draw(cx).clear(cx));
    window.run_until_parked();
    let target = slot_position(&app, &view, RecipeSlot::CraftingResult);
    window.simulate_event(MouseDownEvent {
        position: target,
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    });
    window.simulate_event(MouseUpEvent {
        position: target,
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    });
    window.run_until_parked();
    app.read(|cx| {
        assert_eq!(
            view.read(cx).stage.selected,
            Some(RecipeSlot::CraftingResult)
        );
    });
    let start = point(px(2.), px(2.));
    window.update(|window, cx| {
        view.update(cx, |this, cx| {
            this.palette_down(
                palette_item("minecraft:ice"),
                &MouseDownEvent {
                    position: start,
                    button: MouseButton::Left,
                    click_count: 1,
                    ..Default::default()
                },
                cx,
            );
            this.place_from_palette(palette_item("minecraft:ice"), window, cx);
        });
    });
    app.read(|cx| {
        let tool = view.read(cx);
        assert_eq!(
            tool.recipe()
                .unwrap()
                .slots
                .get(&RecipeSlot::CraftingResult),
            Some(&palette_item("minecraft:ice"))
        );
        assert!(tool.stage.selected.is_none());
    });
    app.quit();
    Ok(())
}

#[test]
fn dropping_a_palette_item_on_the_result_slot_sets_the_result() -> gpui::Result<()> {
    use axlauncher_ui::{point, px, size};
    let (app, mut window, view) = open_tool()?;
    window.simulate_resize(size(px(1128.), px(720.)));
    window.update(|window, cx| window.draw(cx).clear(cx));
    window.run_until_parked();
    let target = slot_position(&app, &view, RecipeSlot::CraftingResult);
    window.update(|window, cx| {
        view.update(cx, |this, cx| {
            this.palette_down(
                palette_item("minecraft:ice"),
                &MouseDownEvent {
                    position: point(px(2.), px(2.)),
                    button: MouseButton::Left,
                    click_count: 1,
                    ..Default::default()
                },
                cx,
            );
        });
        window.draw(cx).clear(cx);
    });
    window.simulate_event(MouseMoveEvent {
        position: target,
        ..Default::default()
    });
    window.simulate_event(MouseUpEvent {
        position: target,
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    });
    window.run_until_parked();
    app.read(|cx| {
        let tool = view.read(cx);
        assert_eq!(
            tool.recipe()
                .unwrap()
                .slots
                .get(&RecipeSlot::CraftingResult),
            Some(&palette_item("minecraft:ice"))
        );
        assert!(tool.stage.drag.is_none());
    });
    app.quit();
    Ok(())
}
