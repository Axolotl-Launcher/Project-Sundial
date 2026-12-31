// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::events::DesktopEvents;
use axlauncher_core::desktop::launching::{self, LoaderKind};
use axlauncher_core::desktop::settings::DownloadOptions;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, AsyncWindowContext, CheckboxState, ClickEvent, Context, Div, Label,
    SharedString, Task, WeakEntity, Window, h_flex, px, quiet_checkbox, v_flex,
};

use crate::i18n::{interpolate, tr};

use super::choices::kind_label;
use super::{CatalogStatus, ProfileCreation};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Compatibility {
    #[default]
    Pending,
    Compatible,
    Incompatible,
    Failed,
}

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

    pub(super) fn selected(&self) -> &[LoaderKind] {
        &self.selected
    }
}

impl ProfileCreation {
    pub(super) fn adjunct_options(&self, cx: &App) -> Vec<LoaderKind> {
        let Some(primary) = self.loader_kind(cx) else {
            return Vec::new();
        };
        LoaderKind::ADJUNCTS
            .into_iter()
            .filter(|kind| primary.supports_adjunct(*kind))
            .collect()
    }

    fn primary_compatibility(&self) -> Compatibility {
        match &self.loader_catalog.status {
            CatalogStatus::Ready => Compatibility::Compatible,
            CatalogStatus::Empty => Compatibility::Incompatible,
            CatalogStatus::Failed(_) => Compatibility::Failed,
            CatalogStatus::Idle | CatalogStatus::Loading => Compatibility::Pending,
        }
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
        self.adjuncts.selected.retain(|kind| options.contains(kind));
        let Some(target) = self.adjunct_target(cx) else {
            self.adjuncts.clear();
            cx.notify();
            return;
        };
        if self.adjuncts.key.as_ref() == Some(&target) {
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
        self.adjuncts.request = Some(request);
        cx.notify();
    }

    fn complete_adjuncts(
        view: WeakEntity<Self>,
        cx: &mut AsyncWindowContext,
        revision: u64,
        checks: Vec<(LoaderKind, Compatibility)>,
        optifabric: Compatibility,
    ) {
        let _ = view.update_in(cx, |view, _, cx| {
            view.apply_adjuncts(revision, checks, optifabric, cx)
        });
    }

    fn apply_adjuncts(
        &mut self,
        revision: u64,
        checks: Vec<(LoaderKind, Compatibility)>,
        optifabric: Compatibility,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.adjuncts.accepts(revision) {
            return;
        }
        self.adjuncts.checks = checks;
        self.adjuncts.optifabric = optifabric;
        self.prune_adjuncts(cx);
    }

    fn prune_adjuncts(&mut self, cx: &mut Context<'_, Self>) {
        let options = self.adjunct_options(cx);
        let selected = std::mem::take(&mut self.adjuncts.selected);
        self.adjuncts.selected = selected
            .into_iter()
            .filter(|kind| options.contains(kind) && self.adjunct_reason(*kind, cx).is_none())
            .collect();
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
        if !primary.optifabric_required(kind) {
            return None;
        }
        match self.adjuncts.optifabric {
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
        let state = if self.adjuncts.selected.contains(&kind) {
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
        .on_change(Self::adjunct_listener(cx, move |form, checked| {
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

    fn adjunct_listener(
        cx: &Context<'_, Self>,
        apply: impl Fn(&mut Self, bool) + 'static,
    ) -> impl Fn(CheckboxState, &ClickEvent, &mut Window, &mut App) + 'static {
        let listener = cx.listener(move |form, state: &CheckboxState, _, cx| {
            apply(form, *state == CheckboxState::Checked);
            cx.notify();
        });
        move |state, _, window, cx| listener(&state, window, cx)
    }

    fn set_adjunct(&mut self, kind: LoaderKind, checked: bool) {
        self.adjuncts.selected.retain(|selected| *selected != kind);
        if checked {
            self.adjuncts.selected.push(kind);
        }
    }
}

async fn check_adjuncts(
    events: &DesktopEvents,
    downloads: &DownloadOptions,
    target: (SharedString, LoaderKind),
) -> (Vec<(LoaderKind, Compatibility)>, Compatibility) {
    let (game, primary) = target;
    let mut checks = Vec::new();
    for kind in applicable(primary) {
        let reply = launching::adjunct_versions(events, downloads.clone(), kind, game.to_string());
        let reachable = reply.await.map(|versions| !versions.is_empty());
        checks.push((kind, compatibility(reachable)));
    }
    (checks, check_companion(events, game, primary).await)
}

fn applicable(primary: LoaderKind) -> impl Iterator<Item = LoaderKind> {
    LoaderKind::ADJUNCTS
        .into_iter()
        .filter(move |kind| primary.supports_adjunct(*kind))
}

async fn check_companion(
    events: &DesktopEvents,
    game: SharedString,
    primary: LoaderKind,
) -> Compatibility {
    let required = LoaderKind::ADJUNCTS
        .into_iter()
        .any(|kind| primary.optifabric_required(kind));
    if !required {
        return Compatibility::Pending;
    }
    let file = launching::optifabric_file(events, game.to_string()).await;
    compatibility(file.map(|file| file.is_some()))
}

fn checking(cx: &App) -> SharedString {
    tr(cx, "instances.create.adjunct.checking-compatibility").into()
}

fn compatibility(compatible: Result<bool, impl std::fmt::Display>) -> Compatibility {
    match compatible {
        Ok(true) => Compatibility::Compatible,
        Ok(false) => Compatibility::Incompatible,
        Err(_) => Compatibility::Failed,
    }
}
