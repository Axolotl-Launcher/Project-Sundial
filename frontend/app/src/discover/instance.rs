// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

use axlauncher_core::desktop::{
    content::{ContentError, ContentInstance, DesktopContent, InstalledProjects, ResourceKind},
    content_catalog::{ProjectKind, SearchTarget},
    instance_model::InstanceKey,
};
use axlauncher_scheduler::UiKey;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{AnyElement, App, Context, ElementId, Task, Window, kind_tab, kind_tabs};

use crate::{
    content_cart::CartKey, event_subscriptions::PanelSubscriptions, i18n::tr,
    ui_scheduler::submit_latest_window_reply,
};

use super::Discover;
use super::project_labels::{kind_icon, kind_label};

#[path = "instance/analysis.rs"]
mod analysis;
#[path = "instance/cart.rs"]
mod cart;
#[path = "instance/choices.rs"]
mod choices;
#[path = "instance/inventory.rs"]
mod inventory;
pub(super) use cart::{Carried, InstanceAction};
pub(crate) use choices::InstanceChoice;

const TARGETS: UiKey = "discover.instance-targets";

pub(crate) enum DiscoverContext {
    Catalog,
    Instance(Box<InstanceSearch>),
}

pub(crate) struct InstanceSearch {
    key: InstanceKey,
    instance: ContentInstance,
    name: String,
    targets: Vec<(ResourceKind, SearchTarget)>,
    selected: usize,
    service: DesktopContent,
    installed: InstallationCheck,
    inventory_task: Option<Task<()>>,
    inventory_events: PanelSubscriptions,
    filter_by_instance: bool,
    /// The resource kind to open on, when the player bound from a kind's results.
    preferred: Option<ProjectKind>,
    /// A project chosen for this instance before its targets and inventory loaded.
    carried: Option<cart::Carried>,
}

enum InstallationCheck {
    Checking,
    Ready(Arc<InstalledProjects>),
    Unavailable,
}

impl InstanceSearch {
    pub(crate) fn new(
        instance: ContentInstance,
        name: String,
        service: DesktopContent,
    ) -> Option<Self> {
        let key = instance.key()?;
        Some(Self {
            key,
            instance,
            name,
            targets: Vec::new(),
            selected: 0,
            service,
            installed: InstallationCheck::Checking,
            inventory_task: None,
            inventory_events: PanelSubscriptions::default(),
            filter_by_instance: true,
            preferred: None,
            carried: None,
        })
    }

    /// Opens on the destination for `kind` once the instance's targets load.
    pub(crate) fn prefer(mut self, kind: ProjectKind) -> Self {
        self.preferred = Some(kind);
        self
    }

    fn selected(&self) -> Option<&(ResourceKind, SearchTarget)> {
        self.targets.get(self.selected)
    }

    fn cart_key(&self) -> Option<CartKey> {
        Some((self.key.clone(), self.selected()?.0))
    }
}

impl Discover {
    fn apply_inventory(
        &mut self,
        key: &CartKey,
        result: Result<Option<InstalledProjects>, ContentError>,
        cx: &mut Context<'_, Self>,
    ) {
        let DiscoverContext::Instance(source) = &mut self.context else {
            return;
        };
        if source.cart_key().as_ref() != Some(key) {
            return;
        }
        source.inventory_task = None;
        let installed = match result {
            Ok(Some(installed)) => installed,
            Ok(None) => return,
            Err(error) => {
                tracing::debug!(%error, "could not read installed content for Discover");
                source.installed = InstallationCheck::Unavailable;
                cx.notify();
                return;
            }
        };
        let satisfied: Vec<_> = self
            .cart
            .entries(key)
            .filter(|(project, _)| installed.contains(project))
            .map(|(project, _)| project.clone())
            .collect();
        source.installed = InstallationCheck::Ready(Arc::new(installed));
        if satisfied.is_empty() {
            self.cart.invalidate_analysis(key);
        } else {
            self.cart.settled(key, &satisfied);
        }
        self.add_carried(cx);
        self.prefetch_plan(key, cx);
        cx.notify();
    }

    /// The key of the install list the page currently adds to.
    pub(in crate::discover) fn cart_key(&self) -> Option<CartKey> {
        self.instance_search().and_then(InstanceSearch::cart_key)
    }

    pub(crate) fn open_instance(
        &mut self,
        mut source: InstanceSearch,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.idle_release = None;
        self.clear_results(cx);
        let scope = match self.scope {
            super::SearchScope::Only(super::Provider::BbsMc) => super::SearchScope::All,
            scope => scope,
        };
        self.set_scope(scope, window, cx);
        source
            .inventory_events
            .rebind(source.service.scope(&source.instance));
        source.inventory_events.subscribe_latest(
            &self.events,
            "discover-inventory-changed",
            Self::inventory_changed,
            cx,
        );
        self.context = DiscoverContext::Instance(Box::new(source));
        self.load_instance_targets(window, cx);
    }

    pub(super) fn open_catalog(&mut self, cx: &mut Context<'_, Self>) {
        if self.instance_search().is_some() {
            self.inventory_scheduler.cancel_pending();
            self.context = DiscoverContext::Catalog;
            self.clear_results(cx);
        }
    }

    /// A sidebar switch ends a direct visit without following its back destination.
    pub(crate) fn leave_discover(&mut self, cx: &mut Context<'_, Self>) {
        if self.is_instance_project() {
            self.restore_catalog(cx);
        }
        self.open_catalog(cx);
        let delay = cx.background_executor().timer(super::CACHE_GRACE);
        self.idle_release = Some(cx.spawn(async move |view, cx| {
            delay.await;
            view.update(cx, Self::release_idle_cache)
                .unwrap_or_else(|error| tracing::debug!(%error, "Discover closed"));
        }));
    }

    /// Refresh installed files when the user returns from another application.
    pub(crate) fn window_activated(&mut self, cx: &mut Context<'_, Self>) {
        self.load_instance_inventory(cx);
    }

    /// Opens unbound browsing; with nothing shown yet, an empty query lists
    /// popular projects.
    pub(crate) fn browse(&mut self, window: &Window, cx: &mut Context<'_, Self>) {
        self.idle_release = None;
        self.open_catalog(cx);
        if self.stashed.is_none() && self.output.is_none() && self.request.is_none() {
            self.submit(window, cx);
        }
    }

    pub(super) fn instance_search(&self) -> Option<&InstanceSearch> {
        match &self.context {
            DiscoverContext::Instance(source) => Some(source),
            DiscoverContext::Catalog => None,
        }
    }

    pub(super) fn target(&self) -> Option<&(ResourceKind, SearchTarget)> {
        self.instance_search()?.selected()
    }

    pub(super) fn destination_index(&self) -> Option<usize> {
        self.instance_search().map(|source| source.selected)
    }

    pub(super) fn search_target(&self) -> Option<&(ResourceKind, SearchTarget)> {
        self.instance_search()
            .filter(|source| source.filter_by_instance)?
            .selected()
    }

    pub(in crate::discover) fn toggle_instance_filters(
        &mut self,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        let DiscoverContext::Instance(source) = &mut self.context else {
            return;
        };
        source.filter_by_instance = !source.filter_by_instance;
        self.clear_results(cx);
        self.submit(window, cx);
    }

    /// The filter summary and whether it applies, while bound to an instance.
    pub(super) fn instance_filter_summary(&self, cx: &App) -> Option<(String, bool)> {
        let source = self.instance_search()?;
        let (_, target) = source.selected()?;
        if !source.filter_by_instance {
            return Some((tr(cx, "discover.no-instance-filters").to_owned(), false));
        }
        let separator = tr(cx, "discover.list-separator");
        let loaders = target
            .loaders()
            .iter()
            .map(|loader| loader_label(loader))
            .collect::<Vec<_>>()
            .join(separator);
        Some((
            format!("Minecraft {} · {loaders}", target.minecraft()),
            true,
        ))
    }

    fn load_instance_targets(&self, window: &Window, cx: &mut Context<'_, Self>) {
        let Some(source) = self.instance_search() else {
            return;
        };
        let (service, instance) = (source.service.clone(), source.instance.clone());
        submit_latest_window_reply(
            &self.inventory_scheduler,
            TARGETS,
            async move { service.browse_targets(&instance).await },
            |view, result, window, cx| view.apply_targets(result, window, cx),
            window,
            cx,
        );
    }

    fn apply_targets(
        &mut self,
        result: Result<Vec<(ResourceKind, SearchTarget)>, ContentError>,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) {
        let DiscoverContext::Instance(source) = &mut self.context else {
            return;
        };
        match result {
            Ok(targets) if !targets.is_empty() => {
                source.selected = preferred_target(&targets, source.preferred).unwrap_or(0);
                source.targets = targets;
                self.load_instance_inventory(cx);
                self.add_carried(cx);
                self.submit(window, cx);
            }
            Ok(_) => self.error = Some(tr(cx, "content-cart.target-unavailable").into()),
            Err(error) => {
                tracing::debug!(%error, "could not read catalog targets for Discover");
                self.error = Some(tr(cx, "content-cart.target-unavailable").into());
            }
        }
    }

    /// The kind tabs while bound to an instance: one tab per destination.
    pub(super) fn render_destinations(&self, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let source = self.instance_search()?;
        source.selected()?;
        let tabs = source
            .targets
            .iter()
            .enumerate()
            .filter_map(|(index, (kind, _))| {
                let kind = ProjectKind::for_resource(*kind)?;
                let active = index == source.selected;
                Some((
                    active,
                    Self::destination_tab(index, kind, active, cx).into_any_element(),
                ))
            });
        Some(kind_tabs("instance-content-kinds", tabs, cx))
    }

    fn destination_tab(
        index: usize,
        kind: ProjectKind,
        selected: bool,
        cx: &Context<'_, Self>,
    ) -> axlauncher_ui::Button {
        let choose = cx.listener(move |view, _: &axlauncher_ui::ClickEvent, window, cx| {
            view.choose_destination(&index, window, cx);
        });
        kind_tab(
            ElementId::named_usize("instance-content-kind", index),
            kind_icon(kind),
            kind_label(kind, cx),
            selected,
            cx,
        )
        .on_click(choose)
    }

    fn choose_destination(
        &mut self,
        index: &usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let DiscoverContext::Instance(source) = &mut self.context else {
            return;
        };
        if *index >= source.targets.len()
            || (*index == source.selected && source.filter_by_instance)
        {
            return;
        }
        let destination_changed = source.selected != *index;
        source.selected = *index;
        source.filter_by_instance = true;
        if destination_changed {
            self.invalidate_inventory(cx);
        }
        self.clear_results(cx);
        self.submit(window, cx);
    }
}

/// The destination for the kind the player was browsing, when the instance has one.
fn preferred_target(
    targets: &[(ResourceKind, SearchTarget)],
    preferred: Option<ProjectKind>,
) -> Option<usize> {
    let preferred = preferred?;
    targets
        .iter()
        .position(|(target, _)| ProjectKind::for_resource(*target) == Some(preferred))
}

pub(in crate::discover) fn loader_label(loader: &str) -> &str {
    match loader {
        "cauldron" => "Cauldron",
        "fabric" => "Fabric",
        "legacy-fabric" => "Legacy Fabric",
        "liteloader" => "LiteLoader",
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        "quilt" => "Quilt",
        "iris" => "Iris",
        "optifine" => "OptiFine",
        _ => loader,
    }
}
