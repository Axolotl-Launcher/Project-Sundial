// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Instance actions on a project: install one project directly, add it to
//! the pending list, and carry it into an instance chosen from its preview.

use std::rc::Rc;

use axlauncher_core::desktop::{
    content::{ContentInstallReport, OperationError, ProjectRef, ResourceKind},
    content_catalog::{ProjectKind, ProjectSummary},
};
use axlauncher_ui::{App, AppContext, Context, WeakEntity, Window};

use crate::{
    content_cart::{
        CartEntry, CartKey,
        review::{Review, ReviewRequest, ReviewTarget},
    },
    ui_scheduler::ui_scheduler,
};

use super::super::project_labels::primary_name;
use super::{Discover, DiscoverContext, InstallationCheck};

/// A project chosen for an instance before the instance was ready to take it.
pub(in crate::discover) struct Carried {
    refs: Vec<ProjectRef>,
    entry: CartEntry,
    kinds: Vec<ProjectKind>,
}

/// What a project's instance action can do right now.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::discover) enum InstanceAction {
    /// The installation check has not finished; installing would guess.
    Checking,
    /// The installation check failed and can be retried.
    Retry,
    /// The project is confirmed installed in the target.
    Installed,
    /// The project can be installed or selected.
    Available { selected: bool },
}

impl Carried {
    pub(in crate::discover) fn new(project: &ProjectSummary, cx: &App) -> Option<Self> {
        Some(Self {
            refs: Discover::project_refs(project)?,
            entry: CartEntry::new(
                primary_name(project, cx).to_owned(),
                project.icon_url.clone(),
            ),
            kinds: project.kinds.clone(),
        })
    }
}

impl Discover {
    /// The instance action for a project, or none when the project does not
    /// belong to the current destination or instance matching is suspended.
    pub(in crate::discover) fn instance_action(
        &self,
        project: &ProjectSummary,
    ) -> Option<InstanceAction> {
        let source = self.instance_search()?;
        let key = source.cart_key()?;
        if !source.filter_by_instance || !project.kinds.contains(&ProjectKind::for_resource(key.1)?)
        {
            return None;
        }
        let refs = Self::project_refs(project)?;
        let selected = self.cart.contains_any(&key, &refs);
        if key.1 == ResourceKind::DataPack {
            return Some(InstanceAction::Available { selected });
        }
        Some(match &source.installed {
            InstallationCheck::Checking => InstanceAction::Checking,
            InstallationCheck::Unavailable => InstanceAction::Retry,
            InstallationCheck::Ready(installed)
                if refs.iter().any(|project| installed.contains(project)) =>
            {
                InstanceAction::Installed
            }
            InstallationCheck::Ready(installed)
                if refs
                    .first()
                    .is_some_and(|project| installed.is_addable(project)) =>
            {
                InstanceAction::Available { selected }
            }
            InstallationCheck::Ready(_) => InstanceAction::Retry,
        })
    }

    pub(in crate::discover) fn retry_installation_check(&mut self, cx: &mut Context<'_, Self>) {
        self.invalidate_inventory(cx);
    }

    pub(in crate::discover) fn project_refs(project: &ProjectSummary) -> Option<Vec<ProjectRef>> {
        let parse = |source: super::super::Provider, id: &str| {
            ProjectRef::parse(&format!("{}:{id}", source.platform()?))
        };
        let main = parse(project.source, &project.id)?;
        let other = project
            .counterpart
            .as_ref()
            .and_then(|(source, id)| parse(*source, id));
        Some(std::iter::once(main).chain(other).collect())
    }

    /// Toggles the project's place in the pending list.
    pub(in crate::discover) fn toggle_selection(
        &mut self,
        project: &ProjectSummary,
        cx: &mut Context<'_, Self>,
    ) {
        if !matches!(
            self.instance_action(project),
            Some(InstanceAction::Available { .. })
        ) {
            return;
        }
        let (Some(key), Some(carried)) = (self.cart_key(), Carried::new(project, cx)) else {
            return;
        };
        self.cart
            .toggle_identity(key.clone(), &carried.refs, carried.entry);
        self.prefetch_plan(&key, cx);
        cx.notify();
    }

    /// Remembers a project for the bound instance and adds it once the
    /// instance can confirm where it goes.
    pub(in crate::discover) fn carry(
        &mut self,
        carried: Option<Carried>,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(carried) = carried else {
            return;
        };
        if let DiscoverContext::Instance(source) = &mut self.context {
            source.carried = Some(carried);
        }
        self.add_carried(cx);
    }

    /// Moves a carried project into the pending list once the instance can
    /// confirm it is not installed.
    pub(in crate::discover) fn add_carried(&mut self, cx: &mut Context<'_, Self>) {
        let DiscoverContext::Instance(source) = &mut self.context else {
            return;
        };
        let Some(key) = source.cart_key() else {
            return;
        };
        let ready = key.1 == ResourceKind::DataPack
            || matches!(source.installed, InstallationCheck::Ready(_));
        if !ready {
            return;
        }
        let Some(carried) = source.carried.take() else {
            return;
        };
        let eligible =
            ProjectKind::for_resource(key.1).is_some_and(|kind| carried.kinds.contains(&kind));
        let addable = key.1 == ResourceKind::DataPack
            || matches!(&source.installed, InstallationCheck::Ready(installed)
                if carried.refs.first().is_some_and(|project| installed.is_addable(project))
                    && !carried.refs.iter().any(|project| installed.contains(project)));
        // An installed project shows as installed and adds nothing; a project
        // already pending stays selected rather than toggling off.
        if !eligible || !addable || self.cart.contains_any(&key, &carried.refs) {
            return;
        }
        self.cart
            .toggle_identity(key.clone(), &carried.refs, carried.entry);
        self.prefetch_plan(&key, cx);
        cx.notify();
    }

    /// Applies a change to the current list, then plans the new selection.
    pub(in crate::discover) fn change_cart(
        &mut self,
        cx: &mut Context<'_, Self>,
        change: impl FnOnce(&mut crate::content_cart::ContentCart, &CartKey),
    ) {
        let Some(key) = self.cart_key() else {
            return;
        };
        change(&mut self.cart, &key);
        self.prefetch_plan(&key, cx);
        cx.notify();
    }

    pub(in crate::discover) fn review_pending(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.cart_inventory_checking() {
            return;
        }
        let Some(key) = self.cart_key() else { return };
        let roots = self.pending_roots(&key);
        let Some(request) = self.review_request(&key, &roots) else {
            return;
        };
        let entity = cx.weak_entity();
        let finished = Rc::new(
            move |report: Result<&ContentInstallReport, OperationError>, cx: &mut App| {
                Self::finish_pending(&entity, &key, &roots, report, cx);
            },
        );
        let ui = ui_scheduler(cx);
        let review = cx.new(|cx| Review::new(request, ui, finished, window, cx));
        self.open_checkout(review, window, cx);
    }

    /// The checked projects the instance does not have yet.
    pub(in crate::discover) fn pending_roots(&self, key: &CartKey) -> Vec<ProjectRef> {
        self.cart
            .selected(key)
            .filter(|project| !self.is_installed_in_cart_target(project))
            .cloned()
            .collect()
    }

    fn review_request(&self, key: &CartKey, roots: &[ProjectRef]) -> Option<ReviewRequest> {
        if roots.is_empty() {
            return None;
        }
        let source = self.instance_search()?;
        let target = self.current_choice().map_or_else(
            || ReviewTarget {
                name: source.name.clone(),
                detail: String::new(),
            },
            |choice| ReviewTarget {
                name: choice.name.clone(),
                detail: format!("Minecraft {}  ·  {}", choice.version, choice.loader),
            },
        );
        let labels = self
            .cart
            .entries(key)
            .filter(|(project, _)| roots.contains(project))
            .map(|(project, entry)| (project.clone(), entry.clone()))
            .collect();
        Some(ReviewRequest {
            service: source.service.clone(),
            instance: source.instance.clone(),
            kind: key.1,
            roots: roots.to_vec(),
            analysis: self.cart.analysis(key).cloned(),
            target,
            labels,
            images: self.images.clone(),
        })
    }

    fn finish_pending(
        entity: &WeakEntity<Self>,
        key: &CartKey,
        projects: &[ProjectRef],
        result: Result<&ContentInstallReport, OperationError>,
        cx: &mut App,
    ) {
        if let Err(error) = entity.update(cx, |view, cx| match result {
            Ok(_) => view.settle_pending(key, projects, cx),
            Err(_) => {
                view.cart.invalidate_analysis(key);
                view.prefetch_plan(key, cx);
            }
        }) {
            tracing::debug!(%error, "Discover closed before the install completed");
        }
    }

    /// Removes completed projects from the pending list, keeping later additions.
    fn settle_pending(
        &mut self,
        key: &CartKey,
        projects: &[ProjectRef],
        cx: &mut Context<'_, Self>,
    ) {
        self.cart.settled(key, projects);
        self.prefetch_plan(key, cx);
        if self.cart_key().as_ref() == Some(key) {
            self.load_instance_inventory(cx);
        }
        cx.notify();
    }
}
