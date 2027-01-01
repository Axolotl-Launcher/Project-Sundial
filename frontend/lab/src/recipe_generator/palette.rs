// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, ElementId, FontWeight, IntoElement, Label, MouseButton, RenderImage,
    SurfaceLevels, div, h_flex, img, px, search_input, v_flex,
};

const PALETTE_RENDER_LIMIT: usize = 400;
const PALETTE_ICON: f32 = 20.;

impl RecipeGenerator {
    pub(super) fn palette_section(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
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
            .debug_selector(|| "recipe-palette-panel".into())
            .flex_1()
            .min_w_0()
            .min_h_0()
            .rounded_xl()
            .border_1()
            .border_color(levels.border)
            .bg(levels.card)
            .p_2()
            .gap_2()
            .child(tabs)
            .child(search)
            .child(div().flex_1().min_h_0().child(axlauncher_ui::page_scroll(
                "recipe-palette",
                v_flex().gap_1().child(content),
            )))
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
                extra: std::collections::BTreeMap::new(),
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
        let dragged = value.clone();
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
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event, _, cx| {
                    this.palette_down(value.clone(), event, cx);
                }),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.place_from_palette(dragged.clone(), window, cx);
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
                extra: std::collections::BTreeMap::new(),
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
}
