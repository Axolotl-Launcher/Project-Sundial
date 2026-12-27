// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Review the output location and recheck the chosen name before starting.
use super::UpgradeEditor;
use crate::i18n::{interpolate, tr};
use axlauncher_core::desktop::{
    content::InstanceUpgradeModAction, data::GameSelection, installation::InstanceUpgradePlan,
    instances::is_visible_instance_name,
};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, App, Context, DesignIcon, Div, FontWeight, Icon, IntoElement, div, h_flex,
    library::{self, Tone, button},
    page_scroll, px, text_input, v_flex,
};

impl UpgradeEditor {
    pub(super) fn output_name(&self, cx: &App) -> Option<String> {
        let name = if self.in_place {
            self.original.clone()
        } else {
            self.copy_name.read(cx).value().trim().to_owned()
        };
        is_visible_instance_name(&name).then_some(name)
    }

    pub(super) fn destination(
        &self,
        plan: &InstanceUpgradePlan,
        target: &GameSelection,
        cx: &Context<'_, Self>,
    ) -> impl IntoElement + use<> {
        let explanation = if !plan.supports_in_place() {
            "upgrade.minecraft-copy-description"
        } else if self.in_place {
            "upgrade.original-description"
        } else {
            "upgrade.copy-description"
        };
        let details = v_flex()
            .flex_shrink_0()
            .w_full()
            .gap_3()
            .rounded(px(14.))
            .p_4()
            .bg(library::surface(cx))
            .when(plan.supports_in_place(), |details| {
                details.child(self.modes(cx))
            })
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(cx, explanation)),
            )
            .child(axlauncher_ui::motion::slide_pane(
                self.name_field(cx),
                "upgrade-mode",
                usize::from(self.in_place),
            ));
        let body = v_flex()
            .gap_3()
            .child(self.versions(target, cx))
            .child(details)
            .child(summary(plan, cx));
        page_scroll("upgrade-destination", body)
    }

    fn modes(&self, cx: &Context<'_, Self>) -> Div {
        let mut modes = h_flex().w_full().gap_2().flex_shrink_0();
        for (replace, key, icon) in [
            (false, "upgrade.copy", DesignIcon::Copy),
            (true, "upgrade.original", DesignIcon::Archive),
        ] {
            let selected = self.in_place == replace;
            modes = modes.child(
                button(key, mode_tone(selected), cx)
                    .flex_1()
                    .h(px(42.))
                    .icon(icon)
                    .debug_selector(move || key.into())
                    .toggled(selected)
                    .label(tr(cx, key))
                    .on_click(cx.listener(move |v, _, w, cx| v.select_mode(replace, w, cx))),
            );
        }
        modes
    }

    fn select_mode(
        &mut self,
        replace: bool,
        window: &mut axlauncher_ui::Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.focus.focus(window, cx);
        self.in_place = replace;
        cx.notify();
    }

    fn name_field(&self, cx: &App) -> Div {
        if self.in_place {
            return v_flex()
                .debug_selector(|| "upgrade-backup".into())
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr(cx, "upgrade.backup")),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.backup_name.clone()),
                );
        }
        let label = tr(cx, "instances.upgrade.copy-name-label");
        v_flex()
            .gap_1()
            .debug_selector(|| "upgrade-copy-name".into())
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(label),
            )
            .child(
                text_input(&self.copy_name, false, cx)
                    .aria_label(label)
                    .id("upgrade-name"),
            )
            .when(self.output_name(cx).is_none(), |v| {
                v.child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().danger)
                        .child(tr(cx, "upgrade.name-required")),
                )
            })
    }

    pub(super) fn success(&self, cx: &App) -> Div {
        let title = if self.in_place {
            "upgrade.original-complete"
        } else {
            "upgrade.copy-complete"
        };
        let name = self.output_name(cx).unwrap_or_default();
        v_flex()
            .debug_selector(|| "upgrade-complete".into())
            .flex_1()
            .min_h_0()
            .gap_3()
            .items_center()
            .justify_center()
            .child(
                Icon::new(DesignIcon::CircleCheck)
                    .size(px(44.))
                    .text_color(cx.theme().success),
            )
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr(cx, title)),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .truncate()
                    .max_w_full()
                    .child(name),
            )
            .when(self.in_place, |v| {
                v.child(div().text_sm().child(format!(
                    "{} · {}",
                    tr(cx, "upgrade.backup"),
                    self.backup_name
                )))
            })
    }
}

fn mode_tone(selected: bool) -> Tone {
    if selected { Tone::Strong } else { Tone::Subtle }
}

fn summary(plan: &InstanceUpgradePlan, cx: &App) -> Div {
    let mut replace = 0;
    let mut disable = 0;
    let mut unverified = 0;
    for item in plan.mods() {
        match item.action() {
            InstanceUpgradeModAction::Disable(_) => disable += 1,
            InstanceUpgradeModAction::Replace(_) => replace += 1,
            InstanceUpgradeModAction::Keep => (),
        }
        unverified += usize::from(item.keeps_unverified());
    }
    let text = interpolate(
        tr(cx, "upgrade.summary"),
        &[
            ("replace", &replace.to_string()),
            ("disable", &disable.to_string()),
            ("unverified", &unverified.to_string()),
        ],
    );
    let color = if disable + unverified > 0 {
        cx.theme().warning
    } else {
        cx.theme().muted_foreground
    };
    div()
        .text_sm()
        .text_color(color)
        .when(!plan.mods().is_empty(), |v| v.child(text))
}
