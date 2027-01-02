// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::TextareaState;

const CUSTOM_TEXTURE_PLACEHOLDER: &str = "https://example.com/texture.png";

const CUSTOM_TAG_LINES: usize = 3;

pub(super) fn text_input(
    window: &mut Window,
    cx: &mut App,
    placeholder: &'static str,
) -> Entity<InputState> {
    cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
}

pub(super) struct Inputs {
    pub(super) group: Entity<InputState>,
    pub(super) name: Entity<InputState>,
    pub(super) experience: Entity<InputState>,
    pub(super) cooking_time: Entity<InputState>,
    pub(super) result_count: Entity<InputState>,
    pub(super) predicates: [Entity<InputState>; 3],
    pub(super) search: Entity<InputState>,
    pub(super) custom_item_id: Entity<InputState>,
    pub(super) custom_item_name: Entity<InputState>,
    pub(super) custom_item_texture: Entity<InputState>,
    pub(super) custom_tag_id: Entity<InputState>,
    pub(super) custom_tag_values: Entity<TextareaState>,
}

impl Inputs {
    pub(super) fn new(window: &mut Window, cx: &mut App) -> Self {
        Self {
            group: text_input(window, cx, tr(cx, "recipe-generator.group-placeholder")),
            name: text_input(window, cx, tr(cx, "recipe-generator.name-placeholder")),
            experience: text_input(window, cx, "0"),
            cooking_time: text_input(window, cx, "200"),
            result_count: text_input(window, cx, "1"),
            predicates: std::array::from_fn(|_| text_input(window, cx, "{}")),
            search: text_input(window, cx, tr(cx, "recipe-generator.search-placeholder")),
            custom_item_id: text_input(window, cx, "minecraft:item_id"),
            custom_item_name: text_input(
                window,
                cx,
                tr(cx, "recipe-generator.custom-name-placeholder"),
            ),
            custom_item_texture: text_input(window, cx, CUSTOM_TEXTURE_PLACEHOLDER),
            custom_tag_id: text_input(window, cx, "namespace:tag_id"),
            custom_tag_values: cx.new(|cx| tag_values_input(window, cx)),
        }
    }

    pub(super) fn refresh_language(&self, window: &mut Window, cx: &mut App) {
        for (field, key) in [
            (&self.group, "recipe-generator.group-placeholder"),
            (&self.name, "recipe-generator.name-placeholder"),
            (&self.search, "recipe-generator.search-placeholder"),
            (
                &self.custom_item_name,
                "recipe-generator.custom-name-placeholder",
            ),
        ] {
            set_placeholder(field, tr(cx, key), window, cx);
        }
    }
}

fn tag_values_input(window: &mut Window, cx: &mut Context<'_, TextareaState>) -> TextareaState {
    TextareaState::new(window, cx)
        .rows(CUSTOM_TAG_LINES)
        .placeholder("minecraft:oak_planks")
}

fn set_placeholder(
    field: &Entity<InputState>,
    placeholder: &'static str,
    window: &mut Window,
    cx: &mut App,
) {
    field.update(cx, |input, cx| {
        input.set_placeholder(placeholder, window, cx)
    });
}

pub(super) fn make_picker<T: Clone + PartialEq + 'static>(
    options: Vec<OptionLabel<T>>,
    selected: &T,
    window: &mut Window,
    cx: &mut App,
) -> Picker<T> {
    let state = cx.new(|cx| SelectState::new(options, Some(IndexPath::default()), window, cx));
    state.update(cx, |picker, cx| {
        picker.set_selected_value(selected, window, cx)
    });
    state
}

pub(super) fn set_input(
    input: &Entity<InputState>,
    value: &str,
    window: &mut Window,
    cx: &mut App,
) {
    input.update(cx, |state, cx| state.set_value(value, window, cx));
}

pub(super) fn set_textarea(
    input: &Entity<TextareaState>,
    value: &str,
    window: &mut Window,
    cx: &mut App,
) {
    input.update(cx, |state, cx| state.set_value(value, window, cx));
}
