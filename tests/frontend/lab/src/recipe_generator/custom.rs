// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn custom_tag_saves_reject_duplicate_ids_and_invalid_entries() -> gpui::Result<()> {
    let (app, mut window, view) = open_tool()?;
    window.update(|window, cx| {
        view.update(cx, |this, cx| {
            this.project.custom_tags.push(CustomTag {
                extra: std::collections::BTreeMap::new(),
                uid: "sample".to_string(),
                id: "example:wood".to_string(),
                values: RecipeGenerator::parse_tag_values("minecraft:stick"),
            });
            this.new_custom_tag(window, cx);
            set_input(&this.inputs.custom_tag_id, "example:wood", window, cx);
            this.save_custom_tag(cx);
            assert_eq!(this.project.custom_tags.len(), 1);
            assert_eq!(
                this.error.as_deref(),
                Some(tr(cx, "recipe-generator.custom.duplicate-tag"))
            );
            set_input(&this.inputs.custom_tag_id, "example:stone", window, cx);
            set_textarea(&this.inputs.custom_tag_values, "not valid", window, cx);
            this.save_custom_tag(cx);
            assert_eq!(this.project.custom_tags.len(), 1);
            assert_eq!(
                this.error.as_deref(),
                Some(tr(cx, "recipe-generator.custom.invalid-entry"))
            );
            set_input(&this.inputs.custom_tag_id, "not valid", window, cx);
            set_textarea(
                &this.inputs.custom_tag_values,
                "minecraft:stick",
                window,
                cx,
            );
            this.save_custom_tag(cx);
            assert_eq!(this.project.custom_tags.len(), 1);
            assert_eq!(
                this.error.as_deref(),
                Some(tr(cx, "recipe-generator.custom.invalid-tag"))
            );
            this.edit_custom_tag("sample", window, cx);
            this.save_custom_tag(cx);
            assert_eq!(this.project.custom_tags.len(), 1);
            assert!(this.editing_tag.is_none());
        });
    });
    app.quit();
    Ok(())
}

fn duplicate_tags() -> Vec<CustomTag> {
    ["one", "two"]
        .into_iter()
        .map(|uid| CustomTag {
            extra: std::collections::BTreeMap::new(),
            uid: uid.to_string(),
            id: "example:wood".to_string(),
            values: RecipeGenerator::parse_tag_values("minecraft:stick"),
        })
        .collect()
}

#[test]
fn custom_item_ids_are_validated_and_duplicate_tags_block_export() -> gpui::Result<()> {
    let (app, mut window, view) = open_tool()?;
    window.update(|window, cx| {
        view.update(cx, |this, cx| {
            this.new_custom_item(window, cx);
            set_input(&this.inputs.custom_item_id, "not valid", window, cx);
            this.save_custom_item(cx);
            assert!(this.project.custom_items.is_empty());
            assert_eq!(
                this.error.as_deref(),
                Some(tr(cx, "recipe-generator.custom.invalid"))
            );
            this.project.custom_tags.extend(duplicate_tags());
            this.save_datapack(window, cx);
            assert_eq!(
                this.error.as_deref(),
                Some(
                    tr(cx, "recipe-generator.custom.export-invalid-tag")
                        .replace("{tag}", "example:wood")
                        .as_str()
                )
            );
            assert!(this.export_task.is_none());
            this.project.custom_tags.clear();
            this.project.custom_tags.push(CustomTag {
                extra: std::collections::BTreeMap::new(),
                uid: "bad".to_string(),
                id: "not valid".to_string(),
                values: RecipeGenerator::parse_tag_values("minecraft:stick"),
            });
            this.save_datapack(window, cx);
            assert_eq!(
                this.error.as_deref(),
                Some(
                    tr(cx, "recipe-generator.custom.export-invalid-tag")
                        .replace("{tag}", "not valid")
                        .as_str()
                )
            );
            this.project.custom_tags.clear();
            this.project.custom_tags.push(CustomTag {
                extra: std::collections::BTreeMap::new(),
                uid: "bad".to_string(),
                id: "example:wood".to_string(),
                values: RecipeGenerator::parse_tag_values("not valid"),
            });
            this.save_datapack(window, cx);
            assert_eq!(
                this.error.as_deref(),
                Some(
                    tr(cx, "recipe-generator.custom.export-invalid-tag")
                        .replace("{tag}", "example:wood")
                        .as_str()
                )
            );
            assert!(this.export_task.is_none());
        });
    });
    app.quit();
    Ok(())
}
