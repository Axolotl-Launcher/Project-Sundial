// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_recipe::{
    RecipeType, default_cooking_time, supports_recipe_category, supports_recipe_group,
    supports_show_notification, supports_smithing_trim_pattern,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, Div, FontWeight, IntoElement, Label, QuietSwitch, SurfaceLevels,
    compact_select, div, h_flex, px, text_input, v_flex,
};

const FIELD_MIN_WIDTH: f32 = 140.;

impl RecipeGenerator {
    pub(super) fn options_section(&self, cx: &Context<'_, Self>) -> AnyElement {
        let levels = SurfaceLevels::current(cx);
        let Some(recipe) = self.recipe() else {
            return div().into_any_element();
        };
        let version = self.selected_version();
        let mut body = v_flex().gap_3();
        body = body.child(self.type_row(recipe, version, cx));
        if supports_recipe_group(version, recipe.recipe_type)
            || recipe.name_mode == NameMode::Manual
        {
            body = body.child(self.name_row(recipe, version, cx));
        }
        if let Some(rows) = self.type_rows(recipe, version, cx) {
            body = body.child(rows);
        }
        if supports_show_notification(version, recipe.recipe_type, recipe.crafting.shapeless) {
            body = body.child(Self::labeled_switch(
                "recipe-show-notification",
                "recipe-generator.show-notification",
                recipe.show_notification,
                cx,
                |this, enabled, cx| this.set_show_notification(enabled, cx),
            ));
        }
        if let Some(naming) = self.naming() {
            body = body.child(
                Label::new(
                    tr(cx, "recipe-generator.auto-name").replace("{name}", &naming.resolved_name),
                )
                .text_xs()
                .text_color(cx.theme().muted_foreground),
            );
        }
        v_flex()
            .p_3()
            .gap_2()
            .rounded_xl()
            .border_1()
            .border_color(levels.border)
            .bg(levels.card)
            .child(
                Label::new(tr(cx, "recipe-generator.options"))
                    .text_sm()
                    .font_weight(FontWeight::BOLD),
            )
            .child(body)
            .into_any_element()
    }

    fn set_show_notification(&mut self, enabled: bool, cx: &mut Context<'_, Self>) {
        if let Some(recipe) = self.recipe_mut() {
            recipe.show_notification = enabled;
        }
        self.recipe_edited(cx);
    }

    fn set_shapeless(&mut self, enabled: bool, cx: &mut Context<'_, Self>) {
        if let Some(recipe) = self.recipe_mut() {
            recipe.crafting.shapeless = enabled;
        }
        self.recipe_edited(cx);
    }

    fn set_two_by_two(&mut self, enabled: bool, cx: &mut Context<'_, Self>) {
        if let Some(recipe) = self.recipe_mut() {
            recipe.crafting.two_by_two = enabled;
        }
        if enabled && let Some(recipe) = self.recipe_mut() {
            clear_two_by_two_slots(recipe);
        }
        self.recipe_edited(cx);
    }

    fn set_keep_whitespace(&mut self, enabled: bool, cx: &mut Context<'_, Self>) {
        if let Some(recipe) = self.recipe_mut() {
            recipe.crafting.keep_whitespace = enabled;
        }
        self.recipe_edited(cx);
    }

    fn set_default_time(&mut self, is_default: bool, cx: &mut Context<'_, Self>) {
        let version = self.selected_version();
        let time = self
            .recipe()
            .filter(|_| !is_default)
            .map(|recipe| default_cooking_time(recipe.recipe_type, version));
        if let Some(recipe) = self.recipe_mut() {
            recipe.cooking.time = time;
        }
        self.recipe_edited(cx);
    }

    fn type_row(
        &self,
        recipe: &RecipeState,
        version: JavaVersionId,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let recipe_type = compact_select(&self.recipe_type, false, cx)
            .id("recipe-type")
            .accessibility_label(tr(cx, "recipe-generator.recipe-type"))
            .w_full();
        let mut row = h_flex().gap_3().items_end().flex_wrap().child(field(
            "recipe-generator.recipe-type",
            recipe_type,
            cx,
        ));
        if supports_recipe_category(version, recipe.recipe_type) {
            let category = compact_select(&self.category, false, cx)
                .id("recipe-category")
                .accessibility_label(tr(cx, "recipe-generator.category"))
                .w_full();
            row = row.child(field("recipe-generator.category", category, cx));
        }
        let name_mode = compact_select(&self.name_mode, false, cx)
            .id("recipe-name-mode")
            .accessibility_label(tr(cx, "recipe-generator.name-mode"))
            .w_full();
        row.child(field("recipe-generator.name-mode", name_mode, cx))
            .into_any_element()
    }

    fn name_row(
        &self,
        recipe: &RecipeState,
        version: JavaVersionId,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let mut row = h_flex().gap_3().items_end().flex_wrap();
        if supports_recipe_group(version, recipe.recipe_type) {
            let group = text_input(&self.inputs.group, false, cx)
                .id("recipe-group")
                .aria_label(tr(cx, "recipe-generator.group"))
                .w_full();
            row = row.child(field("recipe-generator.group", group, cx));
        }
        if recipe.name_mode == NameMode::Manual {
            let name = text_input(&self.inputs.name, false, cx)
                .id("recipe-name")
                .aria_label(tr(cx, "recipe-generator.file-name"))
                .w_full();
            row = row.child(field("recipe-generator.file-name", name, cx));
        }
        row.into_any_element()
    }

    fn type_rows(
        &self,
        recipe: &RecipeState,
        version: JavaVersionId,
        cx: &Context<'_, Self>,
    ) -> Option<AnyElement> {
        match recipe.recipe_type {
            RecipeType::Crafting => Some(self.crafting_rows(recipe, cx)),
            RecipeType::Smelting
            | RecipeType::Blasting
            | RecipeType::Smoking
            | RecipeType::CampfireCooking => Some(self.cooking_rows(recipe, cx)),
            RecipeType::SmithingTrim => self.trim_row(version, cx),
            RecipeType::Brewing => Some(self.brewing_rows(cx)),
            RecipeType::Stonecutter | RecipeType::Smithing | RecipeType::SmithingTransform => {
                self.result_count_row(recipe, cx)
            }
        }
    }

    fn crafting_rows(&self, recipe: &RecipeState, cx: &Context<'_, Self>) -> AnyElement {
        let switches = h_flex()
            .gap_4()
            .flex_wrap()
            .child(Self::labeled_switch(
                "recipe-shapeless",
                "recipe-generator.shapeless",
                recipe.crafting.shapeless,
                cx,
                |this, enabled, cx| this.set_shapeless(enabled, cx),
            ))
            .child(Self::labeled_switch(
                "recipe-two-by-two",
                "recipe-generator.two-by-two",
                recipe.crafting.two_by_two,
                cx,
                |this, enabled, cx| this.set_two_by_two(enabled, cx),
            ))
            .child(Self::labeled_switch(
                "recipe-keep-whitespace",
                "recipe-generator.keep-whitespace",
                recipe.crafting.keep_whitespace,
                cx,
                |this, enabled, cx| this.set_keep_whitespace(enabled, cx),
            ));
        let mut rows = v_flex().gap_3().child(switches);
        if let Some(count) = self.result_count_row(recipe, cx) {
            rows = rows.child(count);
        }
        rows.into_any_element()
    }

    fn cooking_rows(&self, recipe: &RecipeState, cx: &Context<'_, Self>) -> AnyElement {
        let experience = text_input(&self.inputs.experience, false, cx)
            .id("recipe-experience")
            .aria_label(tr(cx, "recipe-generator.experience"))
            .w_full();
        let is_default = recipe.cooking.time.is_none();
        let cooking_time = text_input(&self.inputs.cooking_time, is_default, cx)
            .id("recipe-cooking-time")
            .aria_label(tr(cx, "recipe-generator.cooking-time"))
            .w_full();
        let default_switch = QuietSwitch::new(
            "recipe-default-time",
            tr(cx, "recipe-generator.default-time"),
            is_default,
        )
        .on_change(cx.listener(|this, enabled, _, cx| this.set_default_time(*enabled, cx)));
        h_flex()
            .gap_3()
            .items_end()
            .flex_wrap()
            .child(field("recipe-generator.experience", experience, cx))
            .child(field("recipe-generator.cooking-time", cooking_time, cx))
            .child(default_switch)
            .into_any_element()
    }

    fn trim_row(&self, version: JavaVersionId, cx: &Context<'_, Self>) -> Option<AnyElement> {
        if !supports_smithing_trim_pattern(version) {
            return None;
        }
        let select = compact_select(&self.trim_pattern, false, cx)
            .id("recipe-trim-pattern")
            .accessibility_label(tr(cx, "recipe-generator.trim-pattern"))
            .w_full();
        Some(
            h_flex()
                .gap_3()
                .items_end()
                .child(field("recipe-generator.trim-pattern", select, cx))
                .into_any_element(),
        )
    }

    fn brewing_rows(&self, cx: &Context<'_, Self>) -> AnyElement {
        let potion_keys = [
            "recipe-generator.brewing.input",
            "recipe-generator.brewing.reagent",
            "recipe-generator.brewing.output",
        ];
        let potion_selects = potion_keys
            .into_iter()
            .enumerate()
            .map(|(index, key)| {
                let select = compact_select(&self.potion_pickers[index], false, cx)
                    .id(("recipe-potion", index))
                    .accessibility_label(tr(cx, key))
                    .w_full();
                field(key, select, cx)
            })
            .collect::<Vec<_>>();
        let json_keys = [
            "recipe-generator.brewing.input-json",
            "recipe-generator.brewing.reagent-json",
            "recipe-generator.brewing.output-json",
        ];
        let json_fields = json_keys
            .into_iter()
            .enumerate()
            .map(|(index, key)| {
                let input = text_input(&self.inputs.predicates[index], false, cx)
                    .id(("recipe-predicate", index))
                    .aria_label(tr(cx, key))
                    .w_full();
                field(key, input, cx)
            })
            .collect::<Vec<_>>();
        v_flex()
            .gap_3()
            .child(
                Label::new(tr(cx, "recipe-generator.brewing.title"))
                    .text_xs()
                    .font_weight(FontWeight::BOLD),
            )
            .child(
                Label::new(tr(cx, "recipe-generator.brewing.hint"))
                    .text_xs()
                    .text_color(cx.theme().muted_foreground),
            )
            .child(h_flex().gap_3().flex_wrap().children(potion_selects))
            .child(v_flex().gap_3().children(json_fields))
            .into_any_element()
    }

    fn result_count_row(&self, recipe: &RecipeState, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let slot = result_count_slot(recipe.recipe_type)?;
        let value = recipe.slots.get(&slot)?;
        if value.is_tag() {
            return None;
        }
        let input = text_input(&self.inputs.result_count, false, cx)
            .id("recipe-result-count")
            .aria_label(tr(cx, "recipe-generator.result-count"))
            .w_full();
        Some(
            h_flex()
                .gap_3()
                .items_end()
                .child(field("recipe-generator.result-count", input, cx))
                .into_any_element(),
        )
    }
}

fn clear_two_by_two_slots(recipe: &mut RecipeState) {
    for slot in [
        RecipeSlot::Crafting3,
        RecipeSlot::Crafting6,
        RecipeSlot::Crafting7,
        RecipeSlot::Crafting8,
        RecipeSlot::Crafting9,
    ] {
        recipe.slots.remove(&slot);
    }
}

impl RecipeGenerator {
    fn labeled_switch(
        id: &'static str,
        key: &'static str,
        on: bool,
        cx: &Context<'_, Self>,
        set: fn(&mut Self, bool, &mut Context<'_, Self>),
    ) -> Div {
        h_flex()
            .gap_2()
            .items_center()
            .text_sm()
            .child(Label::new(tr(cx, key)).text_xs())
            .child(
                QuietSwitch::new(id, tr(cx, key), on)
                    .hide_label()
                    .on_change(cx.listener(move |this, enabled, _, cx| set(this, *enabled, cx))),
            )
    }
}

fn field(label: &'static str, control: impl IntoElement, cx: &App) -> Div {
    v_flex()
        .flex_1()
        .min_w(px(FIELD_MIN_WIDTH))
        .gap_1()
        .child(
            Label::new(tr(cx, label))
                .id(label)
                .text_xs()
                .text_color(cx.theme().muted_foreground),
        )
        .child(control)
}
