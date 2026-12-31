// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ui::prelude::*;
use axlauncher_ui::{Context, Entity, IndexPath, InputState, SelectState, Window};

use super::choices::loader_choices;
use super::{ChoiceEvent, Picker, ProfileCreation};
use crate::i18n::{language, text};
use axlauncher_ui::SearchableVec;

pub(super) struct CreationInputs {
    pub(super) name: Entity<InputState>,
    pub(super) manual_game: Entity<InputState>,
    pub(super) manual_build: Entity<InputState>,
    pub(super) minecraft: Entity<Picker>,
    pub(super) loader: Entity<Picker>,
    pub(super) loader_version: Entity<Picker>,
}

impl CreationInputs {
    pub(super) fn new(window: &mut Window, cx: &mut Context<'_, ProfileCreation>) -> Self {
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

    pub(super) fn bind(&self, window: &mut Window, cx: &mut Context<'_, ProfileCreation>) {
        cx.subscribe(&self.name, ProfileCreation::name_changed)
            .detach();
        cx.subscribe(&self.manual_build, ProfileCreation::profile_text_changed)
            .detach();
        cx.subscribe_in(
            &self.manual_game,
            window,
            ProfileCreation::manual_game_changed,
        )
        .detach();
        cx.subscribe_in(&self.minecraft, window, ProfileCreation::picker_changed)
            .detach();
        cx.subscribe_in(&self.loader, window, ProfileCreation::picker_changed)
            .detach();
        cx.subscribe(&self.loader_version, |_, _, _: &ChoiceEvent, cx| {
            cx.notify()
        })
        .detach();
    }
}
