// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::launching::LoaderKind;
use axlauncher_core::desktop::loader_support::{self, ADJUNCT_KINDS};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, AsyncWindowContext, CheckboxState, Context, Div, Label, SharedString, Task,
    WeakEntity, Window, h_flex, px, quiet_checkbox, v_flex,
};

use crate::i18n::{interpolate, tr};

use super::checks::{Compatibility, check_adjuncts, checking};
use super::choices::kind_label;
use super::widgets::checkbox_listener;
use super::{CatalogStatus, LoaderCatalog, ProfileCreation};

#[derive(Default)]
pub(super) struct Adjuncts {
    revision: u64,
    key: Option<(SharedString, LoaderKind)>,
    checks: Vec<(LoaderKind, Compatibility)>,
    optifabric: Compatibility,
    request: Option<Task<()>>,
    selected: Vec<LoaderKind>,
}

impl Adjuncts {
    fn restart(&mut self, key: (SharedString, LoaderKind)) -> u64 {
        self.revision += 1;
        self.key = Some(key);
        self.checks.clear();
        self.optifabric = Compatibility::Pending;
        self.request = None;
        self.revision
    }

    fn accepts(&self, revision: u64) -> bool {
        self.revision == revision
    }

    pub(super) fn clear(&mut self) {
        self.revision += 1;
        self.key = None;
        self.checks.clear();
        self.optifabric = Compatibility::Pending;
        self.request = None;
        self.selected.clear();
    }

    fn compatibility(&self, kind: LoaderKind) -> Compatibility {
        let found = self.checks.iter().find(|(checked, _)| *checked == kind);
        found.map_or(Compatibility::Pending, |(_, compatibility)| *compatibility)
    }

    pub(super) fn selected(&self) -> Vec<LoaderKind> {
        self.selected.clone()
    }

    fn key_is(&self, key: &(SharedString, LoaderKind)) -> bool {
        self.key.as_ref() == Some(key)
    }

    fn set_request(&mut self, revision: u64, request: Task<()>) {
        if self.accepts(revision) {
            self.request = Some(request);
        }
    }

    fn apply(
        &mut self,
        revision: u64,
        checks: Vec<(LoaderKind, Compatibility)>,
        optifabric: Compatibility,
    ) -> bool {
        if !self.accepts(revision) {
            return false;
        }
        self.checks = checks;
        self.optifabric = optifabric;
        true
    }

    fn retain_selected(&mut self, keep: impl Fn(LoaderKind) -> bool) {
        self.selected.retain(|kind| keep(*kind));
    }

    fn set_selected(&mut self, kind: LoaderKind, checked: bool) {
        self.selected.retain(|selected| *selected != kind);
        if checked {
            self.selected.push(kind);
        }
    }

    fn is_selected(&self, kind: LoaderKind) -> bool {
        self.selected.contains(&kind)
    }

    fn optifabric(&self) -> Compatibility {
        self.optifabric
    }
}

impl LoaderCatalog {
    fn compatibility(&self) -> Compatibility {
        match &self.status {
            CatalogStatus::Ready => Compatibility::Compatible,
            CatalogStatus::Empty => Compatibility::Incompatible,
            CatalogStatus::Failed(_) => Compatibility::Failed,
            CatalogStatus::Idle | CatalogStatus::Loading => Compatibility::Pending,
        }
    }
}

impl ProfileCreation {
    pub(super) fn adjunct_options(&self, cx: &App) -> Vec<LoaderKind> {
        let Some(primary) = self.loader_kind(cx) else {
            return Vec::new();
        };
        ADJUNCT_KINDS
            .into_iter()
            .filter(|kind| loader_support::supports_adjunct(primary, *kind))
            .collect()
    }

    fn primary_compatibility(&self) -> Compatibility {
        self.loader_catalog.compatibility()
    }

    fn adjunct_target(&self, cx: &App) -> Option<(SharedString, LoaderKind)> {
        if self.manual {
            return None;
        }
        let game = self.minecraft_value(cx)?;
        let primary = self.loader_kind(cx)?;
        Some((game, primary))
    }

    pub(super) fn refresh_adjuncts(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let options = self.adjunct_options(cx);
        self.adjuncts
            .retain_selected(|kind| options.contains(&kind));
        let Some(target) = self.adjunct_target(cx) else {
            self.adjuncts.clear();
            cx.notify();
            return;
        };
        if self.adjuncts.key_is(&target) {
            cx.notify();
            return;
        }
        let revision = self.adjuncts.restart(target.clone());
        let events = self.events.clone();
        let downloads = self.options.clone();
        let request = cx.spawn_in(window, async move |view, cx| {
            let (checks, optifabric) = check_adjuncts(&events, &downloads, target).await;
            Self::complete_adjuncts(view, cx, revision, checks, optifabric);
        });
        self.adjuncts.set_request(revision, request);
        cx.notify();
    }

    fn complete_adjuncts(
        view: WeakEntity<Self>,
        cx: &mut AsyncWindowContext,
        revision: u64,
        checks: Vec<(LoaderKind, Compatibility)>,
        optifabric: Compatibility,
    ) {
        axlauncher_expected_discard::discard_expected(
            view.update_in(cx, |view, _, cx| {
                view.apply_adjuncts(revision, checks, optifabric, cx)
            }),
            axlauncher_expected_discard::DiscardReason::EntityGone,
        );
    }

    fn apply_adjuncts(
        &mut self,
        revision: u64,
        checks: Vec<(LoaderKind, Compatibility)>,
        optifabric: Compatibility,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.adjuncts.apply(revision, checks, optifabric) {
            return;
        }
        self.prune_adjuncts(cx);
    }

    fn prune_adjuncts(&mut self, cx: &mut Context<'_, Self>) {
        let options = self.adjunct_options(cx);
        let kept = self
            .adjuncts
            .selected()
            .into_iter()
            .filter(|kind| options.contains(kind) && self.adjunct_reason(*kind, cx).is_none())
            .collect::<Vec<_>>();
        self.adjuncts.retain_selected(|kind| kept.contains(&kind));
        cx.notify();
    }

    pub(super) fn adjunct_enabled(&self, kind: LoaderKind, cx: &App) -> bool {
        self.adjunct_options(cx).contains(&kind) && self.adjunct_reason(kind, cx).is_none()
    }

    fn adjunct_reason(&self, kind: LoaderKind, cx: &App) -> Option<SharedString> {
        let game = self.minecraft_value(cx);
        if game.is_none_or(|version| version.trim().is_empty()) {
            return Some(tr(cx, "instances.create.adjunct.select-game-version").into());
        }
        let primary = self.loader_kind(cx)?;
        if self.destination.selected(cx).is_some() {
            return Some(tr(cx, "instances.create.adjunct.instance-only").into());
        }
        self.primary_reason(primary, cx)
            .or_else(|| self.loader_reason(kind, cx))
            .or_else(|| self.companion_reason(primary, kind, cx))
    }

    fn primary_reason(&self, primary: LoaderKind, cx: &App) -> Option<SharedString> {
        match self.primary_compatibility() {
            Compatibility::Pending => Some(checking(cx)),
            Compatibility::Incompatible => {
                Some(tr(cx, "instances.create.adjunct.primary-unsupported").into())
            }
            Compatibility::Failed => Some(
                interpolate(
                    tr(cx, "instances.create.adjunct.compatibility-load-failed"),
                    &[("loader", kind_label(primary))],
                )
                .into(),
            ),
            Compatibility::Compatible => None,
        }
    }

    fn loader_reason(&self, kind: LoaderKind, cx: &App) -> Option<SharedString> {
        match self.adjuncts.compatibility(kind) {
            Compatibility::Pending => Some(checking(cx)),
            Compatibility::Incompatible => Some(
                interpolate(
                    tr(cx, "instances.create.adjunct.unsupported"),
                    &[("loader", kind_label(kind))],
                )
                .into(),
            ),
            Compatibility::Failed => Some(
                interpolate(
                    tr(cx, "instances.create.adjunct.compatibility-load-failed"),
                    &[("loader", kind_label(kind))],
                )
                .into(),
            ),
            Compatibility::Compatible => None,
        }
    }

    fn companion_reason(
        &self,
        primary: LoaderKind,
        kind: LoaderKind,
        cx: &App,
    ) -> Option<SharedString> {
        if !loader_support::optifabric_required(primary, kind) {
            return None;
        }
        match self.adjuncts.optifabric() {
            Compatibility::Pending => Some(checking(cx)),
            Compatibility::Incompatible => {
                Some(tr(cx, "instances.create.adjunct.optifabric-unsupported").into())
            }
            Compatibility::Failed => {
                Some(tr(cx, "instances.create.adjunct.optifabric-load-failed").into())
            }
            Compatibility::Compatible => None,
        }
    }

    pub(super) fn adjunct_section(
        &self,
        disabled: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<Div> {
        if self.manual {
            return None;
        }
        let options = self.adjunct_options(cx);
        if options.is_empty() {
            return None;
        }
        let rows = options
            .into_iter()
            .map(|kind| self.adjunct_row(kind, disabled, window, cx))
            .collect::<Vec<_>>();
        let label = tr(cx, "instances.create.adjunct.label");
        let hint = tr(cx, "instances.create.adjunct.hint");
        Some(
            v_flex()
                .gap_2()
                .w_full()
                .child(Label::new(label).id("profile-adjunct-label").text_sm())
                .child(
                    h_flex()
                        .w_full()
                        .flex_wrap()
                        .gap_x(px(24.))
                        .gap_y(px(12.))
                        .children(rows),
                )
                .child(
                    Label::new(hint)
                        .id("profile-adjunct-hint")
                        .text_sm()
                        .text_color(cx.theme().muted_foreground),
                ),
        )
    }

    fn adjunct_row(
        &self,
        kind: LoaderKind,
        disabled: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let reason = self.adjunct_reason(kind, cx);
        let state = if self.adjuncts.is_selected(kind) {
            CheckboxState::Checked
        } else {
            CheckboxState::Unchecked
        };
        let checkbox = quiet_checkbox(
            format!("creation-adjunct-{}", kind.as_str()),
            kind_label(kind),
            state,
            disabled || reason.is_some(),
            window,
            cx,
        )
        .on_change(checkbox_listener(cx, move |form, checked| {
            form.set_adjunct(kind, checked)
        }));
        let row = v_flex().min_w(px(160.)).gap_1().child(checkbox);
        row.when_some(reason, |row, reason| {
            row.child(
                Label::new(reason)
                    .id(format!("creation-adjunct-reason-{}", kind.as_str()))
                    .text_sm()
                    .text_color(cx.theme().muted_foreground),
            )
        })
    }

    fn set_adjunct(&mut self, kind: LoaderKind, checked: bool) {
        self.adjuncts.set_selected(kind, checked);
    }
}
