// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashSet;

use axlauncher_core::desktop::content::{ContentInstance, DesktopContent};
use axlauncher_ui::Context;

use super::Discover;

#[derive(Clone)]
pub(crate) struct InstanceChoice {
    pub(crate) instance: ContentInstance,
    pub(crate) name: String,
    pub(crate) loader_kind: String,
    pub(crate) loader: String,
    pub(crate) version: String,
}

impl Discover {
    pub(crate) fn set_instance_choices(
        &mut self,
        choices: Vec<InstanceChoice>,
        service: Option<DesktopContent>,
        cx: &mut Context<'_, Self>,
    ) {
        let live: HashSet<_> = choices
            .iter()
            .filter_map(|choice| choice.instance.key())
            .collect();
        self.cart.prune(&live);
        let removed = self.instance_search().is_some_and(|source| {
            !choices
                .iter()
                .any(|choice| choice.instance == source.instance)
        });
        self.choices = choices;
        self.content_service = service;
        if removed {
            self.open_catalog(cx);
        }
        cx.notify();
    }

    pub(in crate::discover) fn instance_choices(&self) -> &[InstanceChoice] {
        &self.choices
    }

    pub(in crate::discover) fn instance_choice_rows(&self) -> Vec<(String, String, bool)> {
        self.choices
            .iter()
            .map(|choice| {
                let detail = format!("{} · {}", choice.version, choice.loader);
                (choice.name.clone(), detail, choice.loader_kind == "vanilla")
            })
            .collect()
    }

    pub(in crate::discover) fn current_choice(&self) -> Option<&InstanceChoice> {
        let source = self.instance_search()?;
        self.choices
            .iter()
            .find(|choice| choice.instance == source.instance)
    }
}
