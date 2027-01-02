// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::PathBuf;

use super::*;
use axlauncher_recipe::{
    CustomTag, DatapackRecipe, PreviewSlot, canonical_resource_id, create_datapack_description,
    create_datapack_files, create_datapack_zip, create_tag_files, current_datapack_file_name,
    encode_preview_png, generate_java_recipe, get_recipe_layout, layout_target_slot,
    render_preview, resolve_recipe_names, result_slots_for_type, slot_keys_for_type,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{AsyncWindowContext, NotificationType, WeakEntity, WindowExt, quiet_toast};

fn tag_export_invalid(tag: &CustomTag, seen: &mut std::collections::BTreeSet<String>) -> bool {
    let valid_id = canonical_resource_id(&tag.id).is_some_and(|canonical| seen.insert(canonical));
    !valid_id
        || tag
            .values
            .iter()
            .any(|entry| canonical_resource_id(&entry.id).is_none())
}

fn slot_is_relevant(recipe_type: RecipeType, slot: RecipeSlot) -> bool {
    slot_keys_for_type(recipe_type).contains(&slot)
        || result_slots_for_type(recipe_type).contains(&slot)
}

impl RecipeGenerator {
    pub(super) fn issues(&self) -> Vec<RecipeIssue> {
        self.recipe()
            .map(|recipe| self.recipe_issues(recipe))
            .unwrap_or_default()
    }

    fn recipe_issues(&self, recipe: &RecipeState) -> Vec<RecipeIssue> {
        let version = self.selected_version();
        let mut issues = validate_recipe(recipe, version, &self.context);
        let Some(resources) = self
            .resources
            .as_ref()
            .filter(|resources| resources.version == version)
        else {
            return issues;
        };
        issues.extend(
            recipe
                .slots
                .iter()
                .filter(|(slot, _)| slot_is_relevant(recipe.recipe_type, **slot))
                .filter_map(|(slot, value)| {
                    let unavailable = match value {
                        SlotValue::Item { id, .. } => resources.item(id).is_none(),
                        SlotValue::VanillaTag { id, .. } => resources.tag(id).is_none(),
                        SlotValue::CustomItem { .. } | SlotValue::CustomTag { .. } => false,
                    };
                    unavailable.then_some(RecipeIssue {
                        code: axlauncher_recipe::RecipeIssueCode::UnavailableResource,
                        slot: Some(*slot),
                    })
                }),
        );
        issues
    }

    pub(super) fn version_ready(&self) -> bool {
        self.resources
            .as_ref()
            .is_some_and(|resources| resources.version == self.selected_version())
    }

    pub(super) fn can_save_json(&self) -> bool {
        self.version_ready() && self.issues().is_empty()
    }

    pub(super) fn all_valid(&self) -> bool {
        self.version_ready()
            && self.selected_version().meta().pack_format.is_some()
            && self
                .project
                .recipes
                .iter()
                .all(|recipe| self.recipe_issues(recipe).is_empty())
    }

    pub(super) fn custom_tag_export_error(&self, cx: &App) -> Option<String> {
        let mut seen = std::collections::BTreeSet::new();
        self.project
            .custom_tags
            .iter()
            .find(|tag| tag_export_invalid(tag, &mut seen))
            .map(|tag| {
                tr(cx, "recipe-generator.custom.export-invalid-tag").replace("{tag}", &tag.id)
            })
    }

    fn save_parent(&self) -> Option<PathBuf> {
        self.root
            .as_ref()
            .map(|root| root.workspace().to_path_buf())
    }

    pub(super) fn save_json(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.can_save_json() {
            return;
        }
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
        if let Some(error) = self.custom_tag_export_error(cx) {
            tracing::warn!(
                error_kind = "recipe-generator.custom.export-invalid-tag",
                "Recipe generator datapack custom tag validation failed"
            );
            self.error = Some(error);
            cx.notify();
            return;
        }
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
        let Some((recipes, product_names)) = self.datapack_recipes(version, cx) else {
            self.error = Some(tr(cx, "recipe-generator.export-invalid").to_string());
            cx.notify();
            return;
        };
        let tags = create_tag_files(&self.project.custom_tags);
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

    fn datapack_recipes(
        &self,
        version: JavaVersionId,
        cx: &App,
    ) -> Option<(Vec<DatapackRecipe>, Vec<String>)> {
        let names = resolve_recipe_names(&self.project.recipes, &self.context);
        let mut recipes = Vec::with_capacity(self.project.recipes.len());
        let mut titles = Vec::with_capacity(self.project.recipes.len());
        for recipe in &self.project.recipes {
            let naming = names.get(&recipe.id)?;
            let json = generate_java_recipe(recipe, version, &self.context).ok()?;
            recipes.push(DatapackRecipe {
                name: naming.resolved_name.clone(),
                json,
            });
            let fallback = || type_label(recipe.recipe_type, cx);
            titles.push(Self::recipe_title(Some(naming), fallback));
        }
        Some((recipes, titles))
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
        let prompt = axlauncher_ui::choose_save_path(&parent, &file_name, cx);
        self.export_task = Some(cx.spawn_in(window, async move |view, cx| {
            Self::write_selected(view, prompt.await, bytes, success_key, cx).await;
        }));
    }

    async fn write_export_file(
        path: PathBuf,
        bytes: Vec<u8>,
        cx: &AsyncWindowContext,
    ) -> std::io::Result<()> {
        cx.background_spawn(async move {
            axlauncher_core::desktop::recipe_generator::save_export(&path, &bytes)
        })
        .await
    }

    async fn write_selected(
        view: WeakEntity<Self>,
        chosen: Result<Option<PathBuf>, String>,
        bytes: Vec<u8>,
        success_key: &'static str,
        cx: &mut AsyncWindowContext,
    ) {
        let result = match chosen {
            Ok(Some(path)) => Self::write_export_file(path, bytes, cx).await,
            Ok(None) => return,
            Err(_) => Err(std::io::ErrorKind::Other.into()),
        };
        view.update_in(cx, |this, window, cx| {
            this.export_finished(result, success_key, window, cx);
        })
        .unwrap_or_else(|_| tracing::debug!("Recipe generator closed"));
    }

    fn export_finished(
        &mut self,
        result: std::io::Result<()>,
        success_key: &'static str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match result {
            Ok(()) => {
                let message = tr(cx, success_key).to_string();
                window.push_notification(quiet_toast(NotificationType::Success, message, cx), cx);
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
