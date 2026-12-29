// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Text fields and picker construction shared by the recipe panels.

use super::*;

/// Example texture address shown as the custom item placeholder.
const CUSTOM_TEXTURE_PLACEHOLDER: &str = "https://example.com/texture.png";

pub(super) fn text_input(
    window: &mut Window,
    cx: &mut App,
    placeholder: &'static str,
) -> Entity<InputState> {
    cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
}

/// Every text field the tool edits, kept alive for the tool's lifetime.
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
    pub(super) custom_tag_values: Entity<InputState>,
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
            custom_tag_values: text_input(window, cx, "minecraft:oak_planks"),
        }
    }
}

pub(super) fn make_picker<T: Clone + PartialEq + 'static>(
    options: Vec<OptionLabel<T>>,
    selected: &T,
    window: &mut Window,
    cx: &mut Context<'_, RecipeGenerator>,
) -> Picker<T> {
    let state = cx.new(|cx| SelectState::new(options, Some(IndexPath::default()), window, cx));
    state.update(cx, |picker, cx| {
        picker.set_selected_value(selected, window, cx)
    });
    state
}
