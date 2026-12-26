// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::RootView;
use axlauncher_core::desktop::instance_model::Instance;
use axlauncher_core::desktop::instance_queries::InstanceArt;

impl RootView {
    pub(in crate::panel::instances) fn artwork_loaded(&self, entry: &Instance) -> bool {
        [InstanceArt::Icon, InstanceArt::Cover]
            .into_iter()
            .all(|kind| {
                self.library
                    .art
                    .state(entry, kind)
                    .is_some_and(|state| !state.busy())
            })
    }
}
