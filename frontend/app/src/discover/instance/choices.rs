// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The instances the install list can target, kept in step with the library.

use std::collections::HashSet;

use axlauncher_core::desktop::content::{ContentInstance, DesktopContent};
use axlauncher_ui::Context;

use super::Discover;

/// An instance the install list can target, as its selector shows it.
#[derive(Clone)]
pub(crate) struct InstanceChoice {
    pub(crate) instance: ContentInstance,
    pub(crate) name: String,
    pub(crate) loader_kind: String,
    pub(crate) loader: String,
    pub(crate) version: String,
}

impl Discover {
    /// Replaces the targetable instances and drops the lists of removed ones.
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

    /// Each instance's name, version and loader, and whether it lacks a mod loader.
    pub(in crate::discover) fn instance_choice_rows(&self) -> Vec<(String, String, bool)> {
        self.choices
            .iter()
            .map(|choice| {
                let detail = format!("{} · {}", choice.version, choice.loader);
                (choice.name.clone(), detail, choice.loader_kind == "vanilla")
            })
            .collect()
    }

    /// The choice for the instance the page is bound to.
    pub(in crate::discover) fn current_choice(&self) -> Option<&InstanceChoice> {
        let source = self.instance_search()?;
        self.choices
            .iter()
            .find(|choice| choice.instance == source.instance)
    }
}
