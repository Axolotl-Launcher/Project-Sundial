// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::discover::InstanceChoice;
use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_ui::Context;

use super::super::RootView;

impl RootView {
    /// Hands Discover the instances its install list can target.
    pub(in crate::panel) fn sync_content_destinations(&mut self, cx: &mut Context<'_, Self>) {
        self.sync_modpack_context(cx);
        if self.instances_page_is_open() {
            self.load_instance_artwork(cx);
        }
        let choices = self
            .instances
            .entries()
            .filter_map(content_choice)
            .collect::<Vec<_>>();
        let service = self
            .paths
            .clone()
            .map(|paths| self.content_client.bind(paths));
        self.discover.update(cx, |view, cx| {
            view.set_instance_choices(choices, service, cx)
        });
    }
}

/// An instance can take catalog content once it has a content folder and a game version.
fn content_choice(entry: &Instance) -> Option<InstanceChoice> {
    let instance = entry.content_instance()?;
    let version = entry.game()?.base()?.to_string();
    let kind = super::loader_kind(entry);
    Some(InstanceChoice {
        instance,
        name: entry.name().to_owned(),
        loader_kind: kind.to_owned(),
        loader: super::loader_label(kind),
        version,
    })
}
