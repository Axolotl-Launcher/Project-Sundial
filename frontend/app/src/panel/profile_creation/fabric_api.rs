// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::installation::CompanionMod;
use axlauncher_core::desktop::launching::LoaderKind;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, CheckboxState, Context, Div, Label, Window, quiet_checkbox, v_flex,
};

use crate::i18n::tr;

use super::ProfileCreation;
use super::widgets::{checkbox_listener, field};

#[derive(Default)]
pub(super) struct FabricApi {
    enabled: bool,
    primary: Option<LoaderKind>,
}

impl ProfileCreation {
    pub(super) fn refresh_fabric_api(&mut self, cx: &App) {
        if self.loader_kind(cx) != Some(LoaderKind::Fabric) {
            self.fabric_api = FabricApi::default();
            return;
        }
        if self.fabric_api.primary != Some(LoaderKind::Fabric) {
            self.fabric_api.primary = Some(LoaderKind::Fabric);
            self.fabric_api.enabled = true;
        }
    }

    fn fabric_api_locked(&self, cx: &App) -> bool {
        self.destination.selected(cx).is_some()
    }

    pub(super) fn companions(&self, cx: &App) -> Vec<CompanionMod> {
        if !self.fabric_api.enabled || self.fabric_api_locked(cx) {
            return Vec::new();
        }
        if self.loader_kind(cx) != Some(LoaderKind::Fabric) {
            return Vec::new();
        }
        vec![CompanionMod::FabricApi]
    }

    pub(super) fn fabric_api_field(
        &self,
        disabled: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<Div> {
        if self.loader_kind(cx) != Some(LoaderKind::Fabric) {
            return None;
        }
        let reason = self
            .fabric_api_locked(cx)
            .then(|| tr(cx, "instances.create.adjunct.instance-only"));
        let state = if self.fabric_api.enabled {
            CheckboxState::Checked
        } else {
            CheckboxState::Unchecked
        };
        let checkbox = quiet_checkbox(
            "creation-fabric-api",
            tr(cx, "instances.create.fabric-api.install"),
            state,
            disabled || reason.is_some(),
            window,
            cx,
        )
        .on_change(checkbox_listener(cx, |form, checked| {
            form.fabric_api.enabled = checked;
        }));
        let body = v_flex().gap_1().child(checkbox).child(
            Label::new(tr(cx, "instances.create.fabric-api.hint"))
                .id("creation-fabric-api-hint")
                .text_sm()
                .text_color(cx.theme().muted_foreground),
        );
        let body = match reason {
            Some(reason) => body.child(
                Label::new(reason)
                    .id("creation-fabric-api-reason")
                    .text_sm()
                    .text_color(cx.theme().muted_foreground),
            ),
            None => body,
        };
        Some(
            field(
                "creation-fabric-api-label",
                tr(cx, "instances.create.fabric-api.label"),
                body,
            )
            .w_full(),
        )
    }
}
