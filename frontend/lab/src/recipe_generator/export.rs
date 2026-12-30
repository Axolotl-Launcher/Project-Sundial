// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::PathBuf;

use super::*;
use axlauncher_recipe::{
    DatapackRecipe, PreviewSlot, create_datapack_description, create_datapack_files,
    create_datapack_zip, create_tag_files, current_datapack_file_name, encode_preview_png,
    generate_java_recipe, get_recipe_layout, layout_target_slot, render_preview,
    resolve_recipe_names,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{AsyncWindowContext, NotificationType, WeakEntity, WindowExt, quiet_toast};

impl RecipeGenerator {
    fn save_parent(&self) -> Option<PathBuf> {
        self.root
            .as_ref()
            .map(|root| root.workspace().to_path_buf())
    }

    pub(super) fn save_json(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(value) = self.generated_json() else {
            return;
        };
        let Some(naming) = self.naming() else {
            return;
        };
        let Ok(bytes) = serde_json::to_vec_pretty(&value) else {
            return;
        };
        let file_name = format!("{}.json", naming.resolved_name);
        self.prompt_and_write(file_name, bytes, "recipe-generator.json-saved", window, cx);
    }

    pub(super) fn save_datapack(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.all_valid() {
            window.push_notification(
                quiet_toast(
                    NotificationType::Error,
                    tr(cx, "recipe-generator.export-invalid").to_string(),
                    cx,
                ),
                cx,
            );
            return;
        }
        let version = self.selected_version();
        let names = resolve_recipe_names(&self.project.recipes, &self.context);
        let recipes: Vec<DatapackRecipe> = self
            .project
            .recipes
            .iter()
            .filter_map(|recipe| {
                let name = names.get(&recipe.id)?.resolved_name.clone();
                let json = generate_java_recipe(recipe, version, &self.context).ok()?;
                Some(DatapackRecipe { name, json })
            })
            .collect();
        let tags = create_tag_files(&self.project.custom_tags);
        let product_names: Vec<String> = self
            .project
            .recipes
            .iter()
            .map(|recipe| {
                names
                    .get(&recipe.id)
                    .map(|naming| naming.sidebar_title.clone())
                    .filter(|title| !title.is_empty())
                    .unwrap_or_else(|| Self::type_label(recipe.recipe_type, cx))
            })
            .collect();
        let description = create_datapack_description(&product_names);
        let bytes = create_datapack_files(version, &recipes, &tags, &description)
            .and_then(|files| create_datapack_zip(&files));
        match bytes {
            Ok(bytes) => {
                let file_name = current_datapack_file_name(version);
                self.prompt_and_write(
                    file_name,
                    bytes,
                    "recipe-generator.datapack-saved",
                    window,
                    cx,
                );
            }
            Err(_) => {
                let key = "recipe-generator.error.datapack";
                tracing::warn!(error_kind = key, "Recipe generator datapack export failed");
                self.error = Some(tr(cx, key).to_string());
                cx.notify();
            }
        }
    }

    pub(super) fn save_preview(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(recipe) = self.recipe().cloned() else {
            return;
        };
        let Some(naming) = self.naming() else {
            return;
        };
        let layout = get_recipe_layout(recipe.recipe_type);
        let slots: Vec<PreviewSlot> = layout
            .slots
            .iter()
            .map(|(layout_slot, _)| {
                let slot = layout_target_slot(recipe.recipe_type, *layout_slot);
                let image = self
                    .slot_texture(slot)
                    .and_then(|texture| self.icons.pixels(&texture).cloned());
                let count = recipe.slots.get(&slot).and_then(SlotValue::count);
                PreviewSlot { slot, image, count }
            })
            .collect();
        let two_by_two = recipe.recipe_type == RecipeType::Crafting && recipe.crafting.two_by_two;
        let bytes = render_preview(recipe.recipe_type, two_by_two, &slots)
            .and_then(|image| encode_preview_png(&image));
        match bytes {
            Ok(bytes) => {
                let file_name = format!("{}.png", naming.resolved_name);
                self.prompt_and_write(
                    file_name,
                    bytes,
                    "recipe-generator.preview-saved",
                    window,
                    cx,
                );
            }
            Err(_) => {
                let key = "recipe-generator.error.preview";
                tracing::warn!(error_kind = key, "Recipe generator preview export failed");
                self.error = Some(tr(cx, key).to_string());
                cx.notify();
            }
        }
    }

    fn prompt_and_write(
        &mut self,
        file_name: String,
        bytes: Vec<u8>,
        success_key: &'static str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(parent) = self.save_parent() else {
            return;
        };
        let prompt = cx.prompt_for_new_path(&parent, Some(&file_name));
        cx.spawn_in(window, async move |view, cx| {
            let chosen = prompt.await.ok().and_then(|result| result.ok()).flatten();
            complete_export(view, cx, chosen, bytes, success_key);
        })
        .detach();
    }

    fn export_finished(
        &mut self,
        result: Result<(), String>,
        success_key: &'static str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match result {
            Ok(()) => {
                let message = tr(cx, success_key).to_string();
                self.notify_success(&message, window, cx);
            }
            Err(_) => self.report_error(cx),
        }
    }

    fn report_error(&mut self, cx: &mut Context<'_, Self>) {
        let key = "recipe-generator.error.export";
        tracing::warn!(error_kind = key, "Recipe generator export write failed");
        self.error = Some(tr(cx, key).to_string());
        cx.notify();
    }
}

fn complete_export(
    view: WeakEntity<RecipeGenerator>,
    cx: &mut AsyncWindowContext,
    chosen: Option<PathBuf>,
    bytes: Vec<u8>,
    success_key: &'static str,
) {
    let Some(path) = chosen else {
        return;
    };
    let result = write_file(path, bytes);
    view.update_in(cx, |this, window, cx| {
        this.export_finished(result, success_key, window, cx);
    })
    .ok();
}

fn write_file(path: PathBuf, bytes: Vec<u8>) -> Result<(), String> {
    std::fs::write(&path, bytes).map_err(|error| error.to_string())
}
