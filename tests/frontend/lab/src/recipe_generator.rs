// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_recipe::{RecipeSlot, RecipeType, SlotValue};
use axlauncher_ui::{Palette, WindowOptions, kit, set_interface_locale};
use gpui::{TestAppContext, VisualTestContext};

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
        assert_eq!(view.selected_version(), JavaVersionId::V26p4);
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

fn set_item(recipe: &mut RecipeState, slot: RecipeSlot, id: &str) {
    recipe.slots.insert(
        slot,
        SlotValue::Item {
            extra: std::collections::BTreeMap::new(),
            id: id.to_string(),
            count: None,
        },
    );
}

#[test]
fn recipe_tools_leave_room_for_the_editor_at_compact_and_wide_widths() -> gpui::Result<()> {
    let (app, mut window, _view) = open_tool()?;
    for (locale, palette) in [
        ("en-US", Palette::Dark),
        ("en-US", Palette::Light),
        ("zh-CN", Palette::Dark),
        ("zh-CN", Palette::Light),
    ] {
        window.update(|_, cx| {
            set_interface_locale(locale, cx);
            palette.apply(cx);
        });
        check_recipe_widths(&mut window);
    }
    app.quit();
    Ok(())
}

fn check_recipe_widths(window: &mut VisualTestContext) {
    use axlauncher_ui::{px, size};
    for (width, height, stacked) in [
        (640., 550., true),
        (1128., 720., false),
        (1440., 800., false),
    ] {
        window.simulate_resize(size(px(width), px(height)));
        window.update(|window, cx| window.draw(cx).clear(cx));
        let editor = window.debug_bounds("recipe-editor-panel").unwrap();
        let list = window.debug_bounds("recipe-list-panel").unwrap();
        let palette = window.debug_bounds("recipe-palette-panel").unwrap();
        assert!(list.left() >= px(0.));
        assert!(editor.right() <= px(width), "{editor:?}");
        assert!(palette.bottom() <= px(height), "{palette:?}");
        assert!(editor.size.width >= px(300.), "{editor:?}");
        assert!(list.right() <= editor.left());
        assert!(palette.right() <= px(width));
        assert!(palette.size.height > px(100.));
        if stacked {
            assert!(list.bottom() <= palette.top());
            assert!(palette.right() <= editor.left());
        } else {
            assert!(editor.right() <= palette.left());
        }
    }
}

#[test]
fn closing_during_load_does_not_reopen_the_project_or_its_resources() -> gpui::Result<()> {
    let directory = tempfile::tempdir()?;
    let root: DataRoot = axlauncher_storage::DataDir::isolated(directory.path())?.into();
    let mut saved = RecipeProject::default();
    saved.recipes.push(RecipeState::new(RecipeType::Smelting));
    axlauncher_core::desktop::recipe_generator::save(&root, &saved)?;
    let (app, mut window, view) = open_tool()?;
    window.update(|_, cx| {
        view.update(cx, |this, cx| {
            this.open(Some(root.clone()), cx);
            assert!(this.bundle.is_none());
            this.close(cx);
        });
    });
    window.run_until_parked();
    window.update(|_, cx| {
        view.update(cx, |this, cx| {
            assert!(this.bundle.is_none());
            assert!(this.resources.is_none());
            assert!(this.palette_items.is_empty());
            assert_eq!(this.project.recipes.len(), 1);
            this.open(Some(root), cx);
        });
    });
    window.run_until_parked();
    window.update(|_, cx| {
        view.update(cx, |this, cx| {
            assert_eq!(this.project, saved);
            assert!(this.resources.is_some());
            assert!(!this.palette_items.is_empty());
            this.close(cx);
            assert!(this.resources.is_none());
            assert!(this.palette_items.is_empty());
        });
    });
    app.quit();
    Ok(())
}

#[test]
fn changing_versions_evicts_rendered_textures_with_reused_names() -> gpui::Result<()> {
    let (app, mut window, _) = open_tool()?;
    window.update(|_, cx| {
        let mut icons = Icons::default();
        let texture = |width| HashMap::from([("ore".into(), image::RgbaImage::new(width, 1))]);
        icons.set_textures(texture(1), cx);
        let old = icons.icon("ore").unwrap();
        assert!(Arc::ptr_eq(&old, &icons.icon("ore").unwrap()));
        icons.set_textures(texture(2), cx);
        assert!(icons.cached("ore").is_none());
        assert!(!Arc::ptr_eq(&old, &icons.icon("ore").unwrap()));
        icons.clear(cx);
        assert!(icons.icon("ore").is_none());
    });
    app.quit();
    Ok(())
}

fn render_experience(window: &mut VisualTestContext, view: &Entity<RecipeGenerator>, value: f64) {
    window.update(|window, cx| {
        view.update(cx, |this, cx| {
            this.recipe_mut().unwrap().cooking.experience = value;
            this.pending_sync = true;
            cx.notify();
        });
        window.draw(cx).clear(cx);
    });
}

#[test]
fn experience_inputs_preserve_large_finite_values_and_fractions() -> gpui::Result<()> {
    let (app, mut window, view) = open_tool()?;
    for (value, expected) in [(1e20, "100000000000000000000"), (1.25, "1.25"), (1., "1")] {
        render_experience(&mut window, &view, value);
        app.read(|cx| {
            let field = &view.read(cx).inputs.experience;
            assert_eq!(field.read(cx).value().as_ref(), expected);
        });
    }
    app.quit();
    Ok(())
}

#[test]
fn recipe_preview_export_stops_after_close_and_reports_write_errors() -> gpui::Result<()> {
    let directory = tempfile::tempdir()?;
    let root: DataRoot = axlauncher_storage::DataDir::isolated(directory.path())?.into();
    let output = directory.path().join("preview.png");
    let (app, mut window, view) = open_tool()?;
    window.update(|_, cx| view.update(cx, |this, _| this.root = Some(root)));
    let export = |window: &mut VisualTestContext| {
        window.update(|window, cx| view.update(cx, |this, cx| this.save_preview(window, cx)));
        assert!(app.did_prompt_for_new_path());
    };
    export(&mut window);
    app.simulate_new_path_selection(|_| None);
    window.run_until_parked();
    app.read(|cx| assert!(view.read(cx).error.is_none()));
    export(&mut window);
    app.simulate_new_path_selection(|_| Some(output.clone()));
    window.run_until_parked();
    assert!(std::fs::read(&output)?.starts_with(b"\x89PNG"));
    export(&mut window);
    app.simulate_new_path_selection(|_| Some(directory.path().to_owned()));
    window.run_until_parked();
    app.read(|cx| {
        assert_eq!(
            view.read(cx).error.as_deref(),
            Some(tr(cx, "recipe-generator.error.export"))
        )
    });
    let late = directory.path().join("late.png");
    export(&mut window);
    window.update(|_, cx| view.update(cx, |this, cx| this.close(cx)));
    app.simulate_new_path_selection(|_| Some(late.clone()));
    window.run_until_parked();
    assert!(!late.exists());
    app.quit();
    Ok(())
}

#[test]
fn custom_tag_editor_preserves_lines_and_clears_new_drafts() -> gpui::Result<()> {
    let (app, mut window, view) = open_tool()?;
    window.update(|window, cx| {
        view.update(cx, |this, cx| {
            let values = "minecraft:stick\n#minecraft:logs\nexample:leaf";
            let tag = CustomTag {
                extra: std::collections::BTreeMap::new(),
                uid: "sample".to_string(),
                id: "example:wood".to_string(),
                values: RecipeGenerator::parse_tag_values(values),
            };
            this.project.custom_tags.push(tag.clone());
            this.edit_custom_tag(&tag.uid, window, cx);
            let input = this.inputs.custom_tag_values.read(cx);
            assert!(input.is_multi_line());
            assert_eq!(input.value().as_ref(), values);
            this.save_custom_tag(cx);
            assert_eq!(this.project.custom_tags, vec![tag]);
            this.new_custom_tag(window, cx);
            assert!(this.inputs.custom_tag_id.read(cx).value().is_empty());
            assert!(this.inputs.custom_tag_values.read(cx).value().is_empty());

            set_input(&this.inputs.custom_item_id, "example:wood", window, cx);
            set_input(&this.inputs.custom_item_name, "Oak", window, cx);
            set_input(&this.inputs.custom_item_texture, "old", window, cx);
            this.new_custom_item(window, cx);
            assert!(this.inputs.custom_item_id.read(cx).value().is_empty());
            assert!(this.inputs.custom_item_name.read(cx).value().is_empty());
            assert!(this.inputs.custom_item_texture.read(cx).value().is_empty());
        });
    });
    app.quit();
    Ok(())
}

#[test]
fn palette_search_and_unsaved_custom_fields_do_not_edit_the_recipe() -> gpui::Result<()> {
    let (app, mut window, view) = open_tool()?;
    window.run_until_parked();
    let original = window.update(|_, cx| {
        view.update(cx, |this, _| {
            let recipe = this.recipe_mut().unwrap();
            recipe.cooking.experience = 37.;
            recipe.clone()
        })
    });
    let fields = app.read(|cx| {
        let inputs = &view.read(cx).inputs;
        [
            inputs.search.clone(),
            inputs.custom_item_id.clone(),
            inputs.custom_tag_id.clone(),
        ]
    });
    for field in fields {
        change_palette_field(&mut window, &field);
        window.run_until_parked();
        app.read(|cx| assert_eq!(view.read(cx).recipe(), Some(&original)));
    }
    app.quit();
    Ok(())
}

fn change_palette_field(window: &mut VisualTestContext, field: &Entity<InputState>) {
    window.update(|window, cx| {
        field.update(cx, |input, cx| {
            input.set_value("minecraft:stick", window, cx);
            cx.emit(InputEvent::Change);
        });
    });
}

#[path = "recipe_generator/custom.rs"]
mod custom;

#[path = "recipe_generator/history.rs"]
mod history;

#[path = "recipe_generator/language.rs"]
mod language;

#[path = "recipe_generator/recovery.rs"]
mod recovery;

#[path = "recipe_generator/stage.rs"]
mod stage_tests;
