// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{Attempt, Guide, Launch, LaunchOutcome, tr, view};
use axlauncher_core::desktop::{diagnostics::CrashSample, launching::GameTermination};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, DesignIcon, GroupBox, Label, NotificationType,
    QuietMenuItem, Window, WindowExt, h_flex, quiet_dropdown, quiet_toast, secondary_button,
    v_flex,
};

const QUICK: &[(CrashSample, &str)] = &[
    (
        CrashSample::IncompatibleMods,
        "crash.rule.incompatible-mods.title",
    ),
    (CrashSample::Multiple, "crash.preview-multiple"),
];

const MORE: &[(CrashSample, &str)] = &[
    (CrashSample::OutOfMemory, "crash.rule.out-of-memory.title"),
    (CrashSample::JavaVersion, "crash.rule.java-version.title"),
    (
        CrashSample::HeapReservation,
        "crash.rule.heap-reservation.title",
    ),
    (
        CrashSample::JavaModuleAccess,
        "crash.rule.java-module-access.title",
    ),
    (CrashSample::OpenJ9, "crash.rule.openj9.title"),
    (
        CrashSample::FabricDependencies,
        "crash.rule.fabric-dependencies.title",
    ),
    (
        CrashSample::ForgeDependencies,
        "crash.rule.forge-dependencies.title",
    ),
    (
        CrashSample::DuplicateMods,
        "crash.rule.duplicate-mods.title",
    ),
    (CrashSample::Mixin, "crash.rule.mixin.title"),
    (CrashSample::MixinTweaker, "crash.rule.mixin-tweaker.title"),
    (
        CrashSample::MissingMainClass,
        "crash.rule.missing-main-class.title",
    ),
    (
        CrashSample::ForgeInstallation,
        "crash.rule.forge-installation.title",
    ),
    (
        CrashSample::GraphicsDriver,
        "crash.rule.graphics-driver.title",
    ),
    (CrashSample::OpenGl, "crash.rule.opengl.title"),
    (
        CrashSample::SignerMismatch,
        "crash.rule.signer-mismatch.title",
    ),
    (CrashSample::Block, "crash.rule.block-crash.title"),
    (CrashSample::Entity, "crash.rule.entity-crash.title"),
    (CrashSample::Manual, "crash.rule.manual-debug-crash.title"),
    (CrashSample::Possible, "crash.preview-possible"),
    (CrashSample::Unknown, "crash.unrecognized"),
    (CrashSample::Silent, "crash.preview-silent"),
];

pub(in crate::panel) fn controls(cx: &App) -> AnyElement {
    let trigger = secondary_button("crash-samples", false, cx)
        .label(tr(cx, "crash.preview-more"))
        .icon(DesignIcon::ChevronDown);
    let picker = quiet_dropdown(trigger, Anchor::TopLeft, false, |menu, window, cx| {
        let mut menu = menu
            .searchable(tr(cx, "crash.preview-search"), window, cx)
            .scrollable(true)
            .max_h(window.viewport_size().height / 2.);
        for &(sample, key) in MORE {
            let item = QuietMenuItem::new(tr(cx, key));
            menu = menu.item(item.on_click(move |window, cx| open(sample, window, cx)));
        }
        menu
    });
    let shortcuts = QUICK.iter().map(|&(sample, key)| {
        secondary_button(key, false, cx)
            .label(tr(cx, key))
            .on_click(move |_, window, cx| open(sample, window, cx))
    });
    GroupBox::new()
        .id("crash-preview")
        .title(
            Label::new(tr(cx, "crash.preview"))
                .text_sm()
                .text_color(cx.theme().muted_foreground),
        )
        .child(
            v_flex()
                .gap_2()
                .child(Label::new(tr(cx, "crash.preview-hint")).text_sm())
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .children(shortcuts)
                        .child(picker),
                ),
        )
        .into_any_element()
}

fn open(sample: CrashSample, window: &mut Window, cx: &mut App) {
    let (report, exit) = match sample.report() {
        Ok(result) => result,
        Err(error) => {
            tracing::error!(%error, "Crash sample analysis failed");
            window.push_notification(
                quiet_toast(
                    NotificationType::Error,
                    tr(cx, "crash.preview-failed").to_owned(),
                    cx,
                ),
                cx,
            );
            return;
        }
    };
    let exit = Some(exit);
    let (outcome, status) = match report.termination() {
        GameTermination::StartupFailed(kind) => (
            LaunchOutcome::StartupFailed(kind),
            Launch::StartupFailed { kind, exit },
        ),
        GameTermination::Crashed(kind) => {
            (LaunchOutcome::Crashed(kind), Launch::Crashed { kind, exit })
        }
        GameTermination::Stopped | GameTermination::Exited => return,
    };
    view::open(
        Guide {
            label: tr(cx, "crash.preview").to_owned(),
            status,
            attempt: Attempt::new(None, outcome),
            action: None,
            report: Some(report.into()),
        },
        window,
        cx,
    );
}

#[cfg(test)]
#[path = "../../../../../../tests/frontend/app/src/panel/instances/crash_dialog/preview.rs"]
mod tests;
