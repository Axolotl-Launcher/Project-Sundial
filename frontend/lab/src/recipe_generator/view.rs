// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Page layout: recipe list, editor column and palette column.

use super::dialogs::{issue_label, open_copyright};
use super::*;
use axlauncher_recipe::default_cooking_time;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Div, FontWeight, IntoElement, Label, NotificationType, PageLayout,
    Render, ScrollableElement, SurfaceLevels, WindowExt, compact_select, div, h_flex,
    primary_button, px, quiet_toast, secondary_button, v_flex,
};

const PALETTE_WIDTH: f32 = 300.;
const JSON_MAX_HEIGHT: f32 = 240.;

impl RecipeGenerator {
    fn sync_if_pending(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if !self.pending_sync {
            return;
        }
        self.pending_sync = false;
        let Some(recipe) = self.recipe().cloned() else {
            return;
        };
        self.syncing = true;
        self.sync_pickers(&recipe, window, cx);
        self.sync_inputs(&recipe, window, cx);
        self.syncing = false;
    }

    fn sync_pickers(
        &mut self,
        recipe: &RecipeState,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let version = self.selected_version();
        let types = type_options(version, cx);
        let recipe_type = coerce_recipe_type_for_version(Some(recipe.recipe_type), version);
        self.recipe_type.update(cx, |picker, cx| {
            picker.set_items(types, window, cx);
            picker.set_selected_value(&recipe_type, window, cx);
        });
        if recipe_type != recipe.recipe_type
            && let Some(current) = self.recipe_mut()
        {
            current.recipe_type = recipe_type;
            current.slots.clear();
            current.category.clear();
        }
        self.version.update(cx, |picker, cx| {
            picker.set_selected_value(&version, window, cx);
        });
        let categories = category_options(recipe.recipe_type, cx);
        self.category.update(cx, |picker, cx| {
            picker.set_items(categories, window, cx);
            picker.set_selected_value(&recipe.category, window, cx);
        });
        self.name_mode.update(cx, |picker, cx| {
            picker.set_selected_value(&recipe.name_mode, window, cx);
        });
        self.trim_pattern.update(cx, |picker, cx| {
            picker.set_selected_value(&recipe.smithing.trim_pattern, window, cx);
        });
        let mut potion_options = vec![OptionLabel::new(
            String::new(),
            tr(cx, "recipe-generator.brewing.any"),
        )];
        for potion in &self.potions {
            let label = self
                .potion_labels
                .get(potion)
                .cloned()
                .unwrap_or_else(|| potion.clone());
            potion_options.push(OptionLabel::new(potion.clone(), label));
        }
        let brewing = recipe.brewing.clone().unwrap_or_default();
        let selected = [
            brewing.input_potion,
            brewing.reagent_potion,
            brewing.output_potion,
        ];
        let [input, reagent, output] = selected;
        self.potion_pickers[0].update(cx, |picker, cx| {
            picker.set_items(potion_options.clone(), window, cx);
            picker.set_selected_value(&input, window, cx);
        });
        self.potion_pickers[1].update(cx, |picker, cx| {
            picker.set_items(potion_options.clone(), window, cx);
            picker.set_selected_value(&reagent, window, cx);
        });
        self.potion_pickers[2].update(cx, |picker, cx| {
            picker.set_items(potion_options, window, cx);
            picker.set_selected_value(&output, window, cx);
        });
    }

    fn sync_inputs(&self, recipe: &RecipeState, window: &mut Window, cx: &mut Context<'_, Self>) {
        let version = self.selected_version();
        let experience = format_experience(recipe.cooking.experience);
        let cooking_time = recipe
            .cooking
            .time
            .unwrap_or_else(|| default_cooking_time(recipe.recipe_type, version))
            .to_string();
        let count = result_count_slot(recipe.recipe_type)
            .and_then(|slot| recipe.slots.get(&slot))
            .and_then(SlotValue::count)
            .unwrap_or(1)
            .to_string();
        set_input(&self.inputs.group, &recipe.group, window, cx);
        set_input(&self.inputs.name, &recipe.name, window, cx);
        set_input(&self.inputs.experience, &experience, window, cx);
        set_input(&self.inputs.cooking_time, &cooking_time, window, cx);
        set_input(&self.inputs.result_count, &count, window, cx);
        let brewing = recipe.brewing.clone().unwrap_or_default();
        let predicates = [
            brewing.input_predicate,
            brewing.reagent_predicate,
            brewing.output_components,
        ];
        for (input, value) in self.inputs.predicates.iter().zip(predicates) {
            set_input(input, &value, window, cx);
        }
    }

    fn header_actions(&self, cx: &Context<'_, Self>) -> Div {
        let version = compact_select(&self.version, false, cx)
            .id("recipe-version")
            .accessibility_label(tr(cx, "recipe-generator.version"))
            .w(px(132.));
        let export = primary_button("recipe-export", !self.all_valid(), cx)
            .label(tr(cx, "recipe-generator.export-datapack"))
            .on_click(cx.listener(|this, _, window, cx| this.save_datapack(window, cx)));
        h_flex()
            .gap_2()
            .items_center()
            .child(version)
            .child(
                secondary_button("recipe-save-json", false, cx)
                    .label(tr(cx, "recipe-generator.save-json"))
                    .on_click(cx.listener(|this, _, window, cx| this.save_json(window, cx))),
            )
            .child(
                secondary_button("recipe-save-preview", false, cx)
                    .label(tr(cx, "recipe-generator.save-preview"))
                    .on_click(cx.listener(|this, _, window, cx| this.save_preview(window, cx))),
            )
            .child(
                secondary_button("recipe-copyright", false, cx)
                    .label(tr(cx, "recipe-generator.copyright"))
                    .on_click(cx.listener(|_, _, window, cx| open_copyright(window, cx))),
            )
            .child(export)
    }

    fn error_row(&self, message: String, layout: PageLayout, cx: &Context<'_, Self>) -> AnyElement {
        let levels = SurfaceLevels::current(cx);
        h_flex()
            .mx(layout.inset())
            .mb_2()
            .px_3()
            .py_2()
            .gap_2()
            .rounded_md()
            .border_1()
            .border_color(levels.border)
            .bg(levels.raised)
            .text_sm()
            .child(Label::new(message).text_color(cx.theme().danger))
            .into_any_element()
    }

    fn editor(&self, cx: &Context<'_, Self>) -> AnyElement {
        v_flex()
            .id("recipe-editor")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .gap_3()
            .overflow_y_scrollbar()
            .child(self.options_section(cx))
            .child(self.stage_section(cx))
            .child(self.json_section(cx))
            .into_any_element()
    }

    fn stage_section(&self, cx: &Context<'_, Self>) -> AnyElement {
        let levels = SurfaceLevels::current(cx);
        let clear = secondary_button("recipe-clear", false, cx)
            .label(tr(cx, "recipe-generator.clear-slots"))
            .on_click(cx.listener(|this, _, _, cx| this.clear_slots(cx)));
        let heading = h_flex()
            .justify_between()
            .items_center()
            .child(
                Label::new(tr(cx, "recipe-generator.preview"))
                    .text_sm()
                    .font_weight(FontWeight::BOLD),
            )
            .child(clear);
        v_flex()
            .p_3()
            .gap_2()
            .rounded_xl()
            .border_1()
            .border_color(levels.border)
            .bg(levels.card)
            .child(heading)
            .child(self.stage_element(cx))
            .children(self.issues_list(cx))
            .into_any_element()
    }

    fn issues_list(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let issues = self.issues();
        if issues.is_empty() {
            return None;
        }
        let levels = SurfaceLevels::current(cx);
        Some(
            v_flex()
                .gap_1()
                .p_3()
                .rounded_md()
                .bg(levels.raised)
                .child(
                    Label::new(
                        tr(cx, "recipe-generator.issues")
                            .replace("{count}", &issues.len().to_string()),
                    )
                    .text_sm()
                    .font_weight(FontWeight::BOLD),
                )
                .children(issues.iter().map(|issue| {
                    Label::new(issue_label(issue, cx))
                        .text_xs()
                        .text_color(cx.theme().danger)
                }))
                .into_any_element(),
        )
    }

    fn json_section(&self, cx: &Context<'_, Self>) -> AnyElement {
        let levels = SurfaceLevels::current(cx);
        let text = self
            .generated_json()
            .and_then(|value| serde_json::to_string_pretty(&value).ok())
            .unwrap_or_default();
        let body = if text.is_empty() {
            Label::new(tr(cx, "recipe-generator.json-placeholder"))
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .into_any_element()
        } else {
            div()
                .text_xs()
                .child(Label::new(text).text_xs())
                .into_any_element()
        };
        v_flex()
            .p_3()
            .gap_2()
            .rounded_xl()
            .border_1()
            .border_color(levels.border)
            .bg(levels.card)
            .child(
                Label::new(tr(cx, "recipe-generator.output"))
                    .text_sm()
                    .font_weight(FontWeight::BOLD),
            )
            .child(
                div()
                    .id("recipe-json")
                    .max_h(px(JSON_MAX_HEIGHT))
                    .overflow_y_scrollbar()
                    .p_3()
                    .rounded_md()
                    .bg(levels.raised)
                    .child(body),
            )
            .into_any_element()
    }

    /// Clears every slot of the selected recipe.
    pub(super) fn clear_slots(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(recipe) = self.recipe_mut() {
            recipe.slots.clear();
        }
        self.recipe_edited(cx);
    }

    /// Shows a success toast after an export finished.
    pub(super) fn notify_success(&self, message: &str, window: &mut Window, cx: &mut App) {
        window.push_notification(
            quiet_toast(NotificationType::Success, message.to_string(), cx),
            cx,
        );
    }
}

impl Render for RecipeGenerator {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.sync_if_pending(window, cx);
        self.warm_icons();
        let layout = PageLayout::new(window);
        let mut page = v_flex()
            .id("recipe-generator")
            .size_full()
            .min_h_0()
            .child(layout.header(
                tr(cx, "recipe-generator.title"),
                self.header_actions(cx),
                cx,
            ));
        if let Some(error) = self.error.clone() {
            page = page.child(self.error_row(error, layout, cx));
        }
        page.child(
            h_flex()
                .flex_1()
                .min_h_0()
                .items_stretch()
                .gap_3()
                .px(layout.inset())
                .pb(px(12.))
                .child(self.sidebar(cx))
                .child(self.editor(cx))
                .child(self.palette_section(window, cx)),
        )
    }
}

fn set_input(
    input: &Entity<InputState>,
    value: &str,
    window: &mut Window,
    cx: &mut Context<'_, RecipeGenerator>,
) {
    input.update(cx, |state, cx| state.set_value(value, window, cx));
}

fn format_experience(value: f64) -> String {
    if value.fract() == 0. {
        format!("{}", value as i64)
    } else {
        value.to_string()
    }
}

/// The palette column width, shared with the view tests.
pub(super) fn palette_width() -> f32 {
    PALETTE_WIDTH
}
