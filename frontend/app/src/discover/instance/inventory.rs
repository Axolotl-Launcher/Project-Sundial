// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use axlauncher_core::desktop::{
    content::{ContentInventoryChanged, ProjectRef, ResourceKind},
    events::EventView,
};
use axlauncher_ui::Context;

use crate::content_cart::destination;

use super::{DiscoverContext, InstallationCheck};
use crate::discover::Discover;

impl Discover {
    pub(crate) fn load_instance_inventory(&mut self, cx: &mut Context<'_, Self>) {
        let DiscoverContext::Instance(source) = &mut self.context else {
            return;
        };
        let Some(key) = source.cart_key() else {
            return;
        };
        let Some(destination) = destination(key.1, None) else {
            return;
        };
        if source.inventory_task.is_some() {
            return;
        }
        let (service, instance) = (source.service.clone(), source.instance.clone());
        let previous = match &source.installed {
            InstallationCheck::Ready(installed) => Some(Arc::clone(installed)),
            _ => None,
        };
        source.inventory_task = Some(cx.spawn(async move |view, cx| {
            let result = service.installed_projects(&instance, destination, previous).await;
            view.update(cx, move |view, cx| view.apply_inventory(&key, result, cx))
                .unwrap_or_else(|error| tracing::debug!(%error, "Discover closed before the installation check completed"));
        }));
        cx.notify();
    }

    pub(super) fn invalidate_inventory(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(key) = self.cart_key() {
            self.cart.invalidate_analysis(&key);
        }
        if let DiscoverContext::Instance(source) = &mut self.context {
            source.inventory_task = None;
            source.installed = InstallationCheck::Checking;
        }
        self.load_instance_inventory(cx);
    }

    pub(super) fn inventory_changed(
        &mut self,
        event: &EventView<ContentInventoryChanged>,
        cx: &mut Context<'_, Self>,
    ) {
        if self
            .instance_search()
            .is_some_and(|source| source.service.scope(&source.instance) == event.scope())
        {
            self.invalidate_inventory(cx);
        }
    }

    pub(in crate::discover) fn cart_inventory_checking(&self) -> bool {
        let Some(source) = self.instance_search() else {
            return false;
        };
        matches!(source.installed, InstallationCheck::Checking)
            && source
                .selected()
                .is_some_and(|(kind, _)| *kind != ResourceKind::DataPack)
    }

    pub(super) fn is_installed_in_cart_target(&self, project: &ProjectRef) -> bool {
        let Some(source) = self.instance_search() else {
            return false;
        };
        source
            .selected()
            .is_some_and(|(kind, _)| *kind != ResourceKind::DataPack)
            && matches!(&source.installed, InstallationCheck::Ready(installed) if installed.contains(project))
    }
}
