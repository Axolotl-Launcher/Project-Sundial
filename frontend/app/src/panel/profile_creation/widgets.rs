// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::{Arc, LazyLock};

use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AnyElement, App, CheckboxState, ClickEvent, Context, Div, Entity, Image, ImageFormat,
    IndexPath, InputState, IntoElement, Label, Pixels, SearchableVec, SelectState, Window, img,
    v_flex,
};

use super::Picker;
use super::choices::loader_choices;
use crate::i18n::{language, text};

pub(super) fn field(label_id: &'static str, label: &'static str, control: impl IntoElement) -> Div {
    v_flex()
        .gap_1()
        .child(Label::new(label).id(label_id).text_sm())
        .child(control)
}

pub(super) fn checkbox_listener<View: 'static>(
    cx: &Context<'_, View>,
    apply: impl Fn(&mut View, bool) + 'static,
) -> impl Fn(CheckboxState, &ClickEvent, &mut Window, &mut App) + 'static {
    let listener = cx.listener(move |form, state: &CheckboxState, _, cx| {
        apply(form, *state == CheckboxState::Checked);
        cx.notify();
    });
    move |state, _, window, cx| listener(&state, window, cx)
}

static MEADOW: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        include_bytes!("../../../assets/creation/meadow.svg").to_vec(),
    ))
});

pub(super) fn meadow(size: Pixels) -> AnyElement {
    img(MEADOW.clone())
        .size(size)
        .flex_shrink_0()
        .into_any_element()
}

pub(super) struct CreationInputs {
    pub(super) name: Entity<InputState>,
    pub(super) manual_game: Entity<InputState>,
    pub(super) manual_build: Entity<InputState>,
    pub(super) minecraft: Entity<Picker>,
    pub(super) loader: Entity<Picker>,
    pub(super) loader_version: Entity<Picker>,
}

impl CreationInputs {
    pub(super) fn new(window: &mut Window, cx: &mut App) -> Self {
        Self {
            name: cx.new(|cx| InputState::new(window, cx)),
            manual_game: cx.new(|cx| InputState::new(window, cx).placeholder("e.g. 1.21.11")),
            manual_build: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(text(language(cx), "instances.create.loader.automatic"))
            }),
            minecraft: cx.new(|cx| {
                SelectState::new(SearchableVec::new(vec![]), None, window, cx).searchable(true)
            }),
            loader: cx.new(|cx| {
                SelectState::new(
                    loader_choices(language(cx)),
                    Some(IndexPath::default()),
                    window,
                    cx,
                )
            }),
            loader_version: cx.new(|cx| {
                SelectState::new(SearchableVec::new(vec![]), None, window, cx).searchable(true)
            }),
        }
    }
}
