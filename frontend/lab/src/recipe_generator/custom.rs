// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_recipe::{CustomItem, TagEntryKind};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, FontWeight, IconName, IntoElement, Label, SurfaceLevels, Textarea, h_flex,
    secondary_button, square_icon_button, text_input, v_flex,
};

impl RecipeGenerator {
    pub(super) fn custom_items_section(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        let add = secondary_button("recipe-add-custom-item", false, cx)
            .label(tr(cx, "recipe-generator.custom.add-item"))
            .on_click(cx.listener(|this, _, window, cx| this.new_custom_item(window, cx)));
        let rows = self
            .project
            .custom_items
            .clone()
            .iter()
            .enumerate()
            .map(|(index, item)| self.custom_item_row(index, item, cx))
            .collect::<Vec<_>>();
        let mut section = v_flex()
            .gap_1()
            .pt_2()
            .child(section_heading(
                "recipe-generator.custom.items",
                add.into_any_element(),
                cx,
            ))
            .children(rows);
        if self.editing_item.is_some() {
            section = section.child(self.custom_item_form(cx));
        }
        section.into_any_element()
    }

    fn custom_item_row(
        &self,
        index: usize,
        item: &CustomItem,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let value = SlotValue::CustomItem {
            extra: std::collections::BTreeMap::new(),
            uid: item.uid.clone(),
            count: None,
        };
        let edit_uid = item.uid.clone();
        let delete_uid = item.uid.clone();
        let label = format!("{} ({})", item.name, item.id);
        let name = h_flex()
            .id(("palette-custom-item", index))
            .flex_1()
            .min_w_0()
            .px_1()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .hover(|row| row.bg(SurfaceLevels::current(cx).raised))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.place_from_palette(value.clone(), window, cx);
            }))
            .child(Label::new(label).text_xs().truncate());
        let edit = square_icon_button(
            ("custom-item-edit", index),
            IconName::Settings,
            tr(cx, "recipe-generator.custom.edit"),
            false,
            cx,
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            this.edit_custom_item(&edit_uid, window, cx);
        }));
        let delete = square_icon_button(
            ("custom-item-delete", index),
            IconName::Delete,
            tr(cx, "recipe-generator.custom.delete"),
            false,
            cx,
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.delete_custom_item(&delete_uid, cx);
        }));
        h_flex()
            .gap_1()
            .items_center()
            .child(name)
            .child(edit)
            .child(delete)
            .into_any_element()
    }

    fn custom_item_form(&self, cx: &Context<'_, Self>) -> AnyElement {
        let id = text_input(&self.inputs.custom_item_id, false, cx)
            .id("custom-item-id")
            .aria_label(tr(cx, "recipe-generator.custom.id"))
            .w_full();
        let name = text_input(&self.inputs.custom_item_name, false, cx)
            .id("custom-item-name")
            .aria_label(tr(cx, "recipe-generator.custom.name"))
            .w_full();
        let texture = text_input(&self.inputs.custom_item_texture, false, cx)
            .id("custom-item-texture")
            .aria_label(tr(cx, "recipe-generator.custom.texture"))
            .w_full();
        let save = secondary_button("custom-item-save", false, cx)
            .label(tr(cx, "recipe-generator.custom.save"))
            .on_click(cx.listener(|this, _, _, cx| this.save_custom_item(cx)));
        let cancel = secondary_button("custom-item-cancel", false, cx)
            .label(tr(cx, "recipe-generator.custom.cancel"))
            .on_click(cx.listener(|this, _, _, cx| this.cancel_custom_item(cx)));
        form_card(
            cx,
            [
                id.into_any_element(),
                name.into_any_element(),
                texture.into_any_element(),
            ],
            save.into_any_element(),
            cancel.into_any_element(),
        )
    }

    pub(super) fn custom_tags_section(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        let add = secondary_button("recipe-add-custom-tag", false, cx)
            .label(tr(cx, "recipe-generator.custom.add-tag"))
            .on_click(cx.listener(|this, _, window, cx| this.new_custom_tag(window, cx)));
        let rows = self
            .project
            .custom_tags
            .clone()
            .iter()
            .enumerate()
            .map(|(index, tag)| self.custom_tag_row(index, &tag.uid, &tag.id, cx))
            .collect::<Vec<_>>();
        let mut section = v_flex()
            .gap_1()
            .pt_2()
            .child(section_heading(
                "recipe-generator.custom.tags",
                add.into_any_element(),
                cx,
            ))
            .children(rows);
        if self.editing_tag.is_some() {
            section = section.child(self.custom_tag_form(cx));
        }
        section.into_any_element()
    }

    fn custom_tag_row(
        &self,
        index: usize,
        uid: &str,
        id: &str,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let value = SlotValue::CustomTag {
            extra: std::collections::BTreeMap::new(),
            uid: uid.to_string(),
        };
        let edit_uid = uid.to_string();
        let delete_uid = uid.to_string();
        let name = h_flex()
            .id(("palette-custom-tag", index))
            .flex_1()
            .min_w_0()
            .px_1()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .hover(|row| row.bg(SurfaceLevels::current(cx).raised))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.place_from_palette(value.clone(), window, cx);
            }))
            .child(Label::new(format!("#{id}")).text_xs().truncate());
        let edit = square_icon_button(
            ("custom-tag-edit", index),
            IconName::Settings,
            tr(cx, "recipe-generator.custom.edit"),
            false,
            cx,
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            this.edit_custom_tag(&edit_uid, window, cx);
        }));
        let delete = square_icon_button(
            ("custom-tag-delete", index),
            IconName::Delete,
            tr(cx, "recipe-generator.custom.delete"),
            false,
            cx,
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.delete_custom_tag(&delete_uid, cx);
        }));
        h_flex()
            .gap_1()
            .items_center()
            .child(name)
            .child(edit)
            .child(delete)
            .into_any_element()
    }

    fn custom_tag_form(&self, cx: &Context<'_, Self>) -> AnyElement {
        let id = text_input(&self.inputs.custom_tag_id, false, cx)
            .id("custom-tag-id")
            .aria_label(tr(cx, "recipe-generator.custom.tag-id"))
            .w_full();
        let values = Textarea::new(&self.inputs.custom_tag_values)
            .accessibility_id("custom-tag-values")
            .aria_label(tr(cx, "recipe-generator.custom.tag-values"))
            .w_full();
        let save = secondary_button("custom-tag-save", false, cx)
            .label(tr(cx, "recipe-generator.custom.save"))
            .on_click(cx.listener(|this, _, _, cx| this.save_custom_tag(cx)));
        let cancel = secondary_button("custom-tag-cancel", false, cx)
            .label(tr(cx, "recipe-generator.custom.cancel"))
            .on_click(cx.listener(|this, _, _, cx| this.cancel_custom_tag(cx)));
        form_card(
            cx,
            [id.into_any_element(), values.into_any_element()],
            save.into_any_element(),
            cancel.into_any_element(),
        )
    }

    pub(super) fn new_custom_item(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        for field in [
            &self.inputs.custom_item_id,
            &self.inputs.custom_item_name,
            &self.inputs.custom_item_texture,
        ] {
            set_input(field, "", window, cx);
        }
        self.editing_item = Some(None);
        cx.notify();
    }

    fn cancel_custom_item(&mut self, cx: &mut Context<'_, Self>) {
        self.editing_item = None;
        cx.notify();
    }

    pub(super) fn new_custom_tag(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        set_input(&self.inputs.custom_tag_id, "", window, cx);
        self.set_tag_values("", window, cx);
        self.editing_tag = Some(None);
        cx.notify();
    }

    fn cancel_custom_tag(&mut self, cx: &mut Context<'_, Self>) {
        self.editing_tag = None;
        cx.notify();
    }

    fn edit_custom_item(&mut self, uid: &str, window: &mut Window, cx: &mut Context<'_, Self>) {
        let found = self
            .project
            .custom_items
            .iter()
            .find(|item| item.uid == uid)
            .cloned();
        if let Some(item) = found {
            set_input(&self.inputs.custom_item_id, &item.id, window, cx);
            set_input(&self.inputs.custom_item_name, &item.name, window, cx);
            set_input(&self.inputs.custom_item_texture, &item.texture, window, cx);
        }
        self.editing_item = Some(Some(uid.to_string()));
        cx.notify();
    }

    fn set_tag_values(&self, text: &str, window: &mut Window, cx: &mut App) {
        self.inputs
            .custom_tag_values
            .update(cx, |state, cx| state.set_value(text, window, cx));
    }

    pub(super) fn edit_custom_tag(
        &mut self,
        uid: &str,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let found = self
            .project
            .custom_tags
            .iter()
            .find(|tag| tag.uid == uid)
            .cloned();
        if let Some(tag) = found {
            set_input(&self.inputs.custom_tag_id, &tag.id, window, cx);
            self.set_tag_values(&tag_entries_text(&tag.values), window, cx);
        }
        self.editing_tag = Some(Some(uid.to_string()));
        cx.notify();
    }
}

fn tag_entries_text(entries: &[TagValue]) -> String {
    let mut text = String::new();
    for (index, entry) in entries.iter().enumerate() {
        if index > 0 {
            text.push('\n');
        }
        if entry.kind == TagEntryKind::Tag {
            text.push('#');
        }
        text.push_str(&entry.id);
    }
    text
}

fn section_heading(key: &'static str, action: AnyElement, cx: &App) -> AnyElement {
    h_flex()
        .justify_between()
        .items_center()
        .child(
            Label::new(tr(cx, key))
                .text_xs()
                .font_weight(FontWeight::BOLD),
        )
        .child(action)
        .into_any_element()
}

fn form_card(
    cx: &App,
    fields: impl IntoIterator<Item = AnyElement>,
    save: AnyElement,
    cancel: AnyElement,
) -> AnyElement {
    v_flex()
        .gap_2()
        .p_2()
        .rounded_md()
        .bg(SurfaceLevels::current(cx).raised)
        .children(fields)
        .child(h_flex().gap_2().child(save).child(cancel))
        .into_any_element()
}
