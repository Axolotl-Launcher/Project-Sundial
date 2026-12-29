// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Item and tag palette with search, custom entries and click-to-place.

use super::*;
use axlauncher_recipe::{RecipeType, SlotValue};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, ElementId, FontWeight, IntoElement, Label, NotificationType,
    RenderImage, ScrollableElement, SurfaceLevels, WindowExt, div, h_flex, img, px, quiet_toast,
    search_input, v_flex,
};

/// Upper bound of palette rows rendered at once; search narrows the rest.
const PALETTE_RENDER_LIMIT: usize = 400;
const PALETTE_ICON: f32 = 20.;

impl RecipeGenerator {
    /// The palette column.
    pub(super) fn palette_section(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let levels = SurfaceLevels::current(cx);
        let tabs = h_flex()
            .gap_1()
            .child(self.tab_button(PaletteTab::Items, "recipe-generator.items", cx))
            .child(self.tab_button(PaletteTab::Tags, "recipe-generator.tags", cx));
        let search = search_input(&self.inputs.search, false, false, cx)
            .id("recipe-search")
            .aria_label(tr(cx, "recipe-generator.search"))
            .w_full();
        let content: AnyElement = match self.palette_tab {
            PaletteTab::Items => self.items_tab(cx),
            PaletteTab::Tags => self.tags_tab(cx),
        };
        v_flex()
            .w(px(super::view::palette_width()))
            .flex_shrink_0()
            .min_h_0()
            .rounded_xl()
            .border_1()
            .border_color(levels.border)
            .bg(levels.card)
            .p_2()
            .gap_2()
            .child(tabs)
            .child(search)
            .child(
                v_flex()
                    .id("recipe-palette")
                    .flex_1()
                    .min_h_0()
                    .gap_1()
                    .overflow_y_scrollbar()
                    .child(content),
            )
            .into_any_element()
    }

    fn tab_button(&self, tab: PaletteTab, key: &'static str, cx: &Context<'_, Self>) -> AnyElement {
        let active = self.palette_tab == tab;
        div()
            .id(("recipe-tab", tab as usize))
            .flex_1()
            .px_2()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .text_xs()
            .text_center()
            .when(active, |tab| {
                tab.bg(cx.theme().primary.opacity(0.16))
                    .text_color(cx.theme().primary)
                    .font_weight(FontWeight::BOLD)
            })
            .on_click(cx.listener(move |this, _, _, cx| this.select_tab(tab, cx)))
            .child(tr(cx, key))
            .into_any_element()
    }

    fn select_tab(&mut self, tab: PaletteTab, cx: &mut Context<'_, Self>) {
        self.palette_tab = tab;
        cx.notify();
    }

    fn visible_palette(&self, cx: &App) -> Vec<usize> {
        let query = self.inputs.search.read(cx).value().trim().to_lowercase();
        self.palette_items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                query.is_empty()
                    || item.name.to_lowercase().contains(&query)
                    || item.id.to_lowercase().contains(&query)
            })
            .map(|(index, _)| index)
            .take(PALETTE_RENDER_LIMIT)
            .collect()
    }

    fn items_tab(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        let visible = self.visible_palette(cx);
        let mut rows = Vec::with_capacity(visible.len());
        for index in visible {
            let item = &self.palette_items[index];
            let image = item
                .texture
                .as_deref()
                .and_then(|texture| self.icons.icon(texture));
            let value = SlotValue::Item {
                id: item.id.clone(),
                count: None,
            };
            rows.push(self.palette_row(
                ("palette-item", index),
                image,
                item.name.clone(),
                value,
                cx,
            ));
        }
        v_flex()
            .gap_1()
            .children(rows)
            .child(self.custom_items_section(cx))
            .into_any_element()
    }

    fn palette_row(
        &self,
        id: impl Into<ElementId>,
        image: Option<Arc<RenderImage>>,
        label: String,
        value: SlotValue,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let levels = SurfaceLevels::current(cx);
        let icon: AnyElement = match image {
            Some(image) => img(image)
                .w(px(PALETTE_ICON))
                .h(px(PALETTE_ICON))
                .flex_shrink_0()
                .into_any_element(),
            None => div()
                .w(px(PALETTE_ICON))
                .h(px(PALETTE_ICON))
                .flex_shrink_0()
                .rounded_sm()
                .bg(levels.raised)
                .into_any_element(),
        };
        h_flex()
            .id(id)
            .gap_2()
            .items_center()
            .px_1()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .hover(|row| row.bg(levels.raised))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.place_from_palette(value.clone(), window, cx);
            }))
            .child(icon)
            .child(Label::new(label).text_xs().truncate())
            .into_any_element()
    }

    fn tags_tab(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        let query = self.inputs.search.read(cx).value().trim().to_lowercase();
        let mut rows = Vec::new();
        for (index, tag) in self
            .context
            .vanilla_tag_ids()
            .into_iter()
            .filter(|tag| query.is_empty() || tag.to_lowercase().contains(&query))
            .enumerate()
        {
            let value = SlotValue::VanillaTag {
                id: tag.to_string(),
            };
            let texture = self.tag_texture(tag);
            let image = texture.as_deref().and_then(|key| self.icons.icon(key));
            rows.push(self.palette_row(
                ("palette-tag", index),
                image,
                format!("#{tag}"),
                value,
                cx,
            ));
        }
        v_flex()
            .gap_1()
            .children(rows)
            .child(self.custom_tags_section(cx))
            .into_any_element()
    }

    pub(super) fn tag_texture(&self, tag: &str) -> Option<String> {
        self.context.tag_members(tag).iter().find_map(|member| {
            self.context
                .item(member)
                .and_then(|item| item.texture.clone())
        })
    }

    /// Places a palette value into the first empty slot the recipe accepts.
    pub(super) fn place_from_palette(
        &mut self,
        value: SlotValue,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(recipe) = self.recipe_mut() else {
            return;
        };
        let slot = auto_place_slots(recipe)
            .into_iter()
            .find(|slot| !recipe.slots.contains_key(slot));
        match slot {
            Some(slot) => {
                recipe.slots.insert(slot, value);
                self.recipe_edited(cx);
            }
            None => {
                window.push_notification(
                    quiet_toast(
                        NotificationType::Info,
                        tr(cx, "recipe-generator.grid-full").to_string(),
                        cx,
                    ),
                    cx,
                );
            }
        }
    }
}

/// The editable slots a palette click fills, in placement order.
fn auto_place_slots(recipe: &axlauncher_recipe::RecipeState) -> Vec<RecipeSlot> {
    match recipe.recipe_type {
        RecipeType::Crafting => [
            RecipeSlot::Crafting1,
            RecipeSlot::Crafting2,
            RecipeSlot::Crafting3,
            RecipeSlot::Crafting4,
            RecipeSlot::Crafting5,
            RecipeSlot::Crafting6,
            RecipeSlot::Crafting7,
            RecipeSlot::Crafting8,
            RecipeSlot::Crafting9,
        ]
        .into_iter()
        .filter(|slot| !drag::is_disabled(recipe, *slot))
        .collect(),
        RecipeType::Smelting
        | RecipeType::Blasting
        | RecipeType::Smoking
        | RecipeType::CampfireCooking => vec![RecipeSlot::CookingIngredient],
        RecipeType::Brewing => vec![RecipeSlot::BrewingInput, RecipeSlot::BrewingReagent],
        RecipeType::Stonecutter => vec![RecipeSlot::StonecutterIngredient],
        RecipeType::Smithing | RecipeType::SmithingTrim | RecipeType::SmithingTransform => vec![
            RecipeSlot::SmithingTemplate,
            RecipeSlot::SmithingBase,
            RecipeSlot::SmithingAddition,
        ],
    }
}
