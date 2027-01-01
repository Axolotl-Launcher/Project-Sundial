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
            this.inputs
                .custom_tag_values
                .update(cx, |state, cx| state.set_value("not valid", window, cx));
            this.save_custom_tag(cx);
            assert_eq!(this.project.custom_tags.len(), 1);
            assert_eq!(
                this.error.as_deref(),
                Some(tr(cx, "recipe-generator.custom.invalid-entry"))
            );
            set_input(&this.inputs.custom_tag_id, "not valid", window, cx);
            this.inputs
                .custom_tag_values
                .update(cx, |state, cx| state.set_value("minecraft:stick", window, cx));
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
