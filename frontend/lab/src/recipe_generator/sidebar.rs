// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Recipe list column: rows, selection and recipe actions.

use super::*;
use axlauncher_recipe::{ResolvedRecipeNaming, resolve_recipe_names};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, FontWeight, IconName, IntoElement, Label, ScrollableElement,
    SurfaceLevels, div, h_flex, px, square_icon_button, v_flex,
};
use std::collections::HashMap;

const SIDEBAR_WIDTH: f32 = 224.;

impl RecipeGenerator {
    pub(super) fn sidebar(&self, cx: &Context<'_, Self>) -> AnyElement {
        let levels = SurfaceLevels::current(cx);
        let names = resolve_recipe_names(&self.project.recipes, &self.context);
        let rows = self
            .project
            .recipes
            .iter()
            .enumerate()
            .map(|(index, recipe)| self.recipe_row(index, recipe, &names, cx))
            .collect::<Vec<_>>();
        v_flex()
            .w(px(SIDEBAR_WIDTH))
            .flex_shrink_0()
            .min_h_0()
            .rounded_xl()
            .border_1()
            .border_color(levels.border)
            .bg(levels.card)
            .p_2()
            .gap_2()
            .child(self.sidebar_heading(cx))
            .child(
                v_flex()
                    .id("recipe-list")
                    .flex_1()
                    .min_h_0()
                    .gap_1()
                    .overflow_y_scrollbar()
                    .children(rows),
            )
            .into_any_element()
    }

    fn sidebar_heading(&self, cx: &Context<'_, Self>) -> AnyElement {
        let action = |id: &'static str, icon: IconName, key: &'static str| {
            square_icon_button(id, icon, tr(cx, key), false, cx)
        };
        h_flex()
            .justify_between()
            .items_center()
            .child(
                Label::new(tr(cx, "recipe-generator.recipes"))
                    .text_sm()
                    .font_weight(FontWeight::BOLD),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        action("recipe-new", IconName::Plus, "recipe-generator.new")
                            .on_click(cx.listener(|this, _, _, cx| this.new_recipe(cx))),
                    )
                    .child(
                        action("recipe-clone", IconName::Copy, "recipe-generator.clone")
                            .on_click(cx.listener(|this, _, _, cx| this.clone_recipe(cx))),
                    )
                    .child(
                        action("recipe-delete", IconName::Delete, "recipe-generator.delete")
                            .on_click(cx.listener(|this, _, _, cx| this.delete_recipe(cx))),
                    ),
            )
            .into_any_element()
    }

    fn recipe_row(
        &self,
        index: usize,
        recipe: &RecipeState,
        names: &HashMap<String, ResolvedRecipeNaming>,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let levels = SurfaceLevels::current(cx);
        let id = recipe.id.clone();
        let selected = recipe.id == self.project.selected_recipe_id;
        let naming = names.get(&recipe.id);
        let type_label = Self::type_label(recipe.recipe_type, cx);
        let title = naming
            .map(|naming| naming.sidebar_title.clone())
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| type_label.clone());
        let file_name = naming
            .map(|naming| naming.resolved_name.clone())
            .unwrap_or_default();
        div()
            .id(("recipe-row", index))
            .px_2()
            .py_2()
            .rounded_md()
            .cursor_pointer()
            .border_1()
            .border_color(if selected {
                cx.theme().primary
            } else {
                levels.border.opacity(0.)
            })
            .when(selected, |row| row.bg(cx.theme().primary.opacity(0.12)))
            .hover(|row| row.bg(levels.raised))
            .on_click(cx.listener(move |this, _, _, cx| this.select_recipe(&id, cx)))
            .child(
                v_flex()
                    .gap_1()
                    .child(Label::new(title).text_sm().truncate())
                    .child(
                        Label::new(format!("{type_label} · {file_name}"))
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .truncate(),
                    ),
            )
            .into_any_element()
    }
}
