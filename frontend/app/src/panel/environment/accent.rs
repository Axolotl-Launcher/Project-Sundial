// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::settings::AccentPreferences;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Accent, ActiveTheme, App, Button, ButtonVariants, Context, DesignIcon, Disableable, Div,
    ElementId, Icon, QuietTabs, SharedString, Window, div, h_flex, px, rgb, v_flex,
};

use super::RootView;
use crate::i18n::tr;

mod editor;

const RECENT_ACCENT_LIMIT: usize = 6;
const PRESETS: [(&str, [u8; 3]); 8] = [
    ("settings.accent.pink", [218, 37, 118]),
    ("settings.accent.violet", [137, 84, 217]),
    ("settings.accent.indigo", [89, 101, 216]),
    ("settings.accent.blue", [22, 116, 209]),
    ("settings.accent.teal", [0, 135, 127]),
    ("settings.accent.green", [40, 132, 72]),
    ("settings.accent.orange", [196, 91, 24]),
    ("settings.accent.red", [209, 61, 80]),
];

fn custom(value: [u8; 3]) -> bool {
    !PRESETS.iter().any(|(_, color)| *color == value)
}

fn remember(recent: &mut Vec<[u8; 3]>, color: [u8; 3]) {
    if !custom(color) {
        return;
    }
    recent.retain(|&entry| entry != color);
    recent.insert(0, color);
    recent.truncate(RECENT_ACCENT_LIMIT);
}

impl RootView {
    pub(super) fn remember_accent(&mut self, saved: AccentPreferences) {
        if self
            .settings
            .as_ref()
            .is_some_and(|before| before.accent().rgb != saved.rgb)
        {
            remember(&mut self.recent_accents, saved.rgb);
        }
    }

    fn choose_color(&mut self, rgb: [u8; 3], window: &mut Window, cx: &mut Context<'_, Self>) {
        let choice = AccentPreferences { rgb, ..self.accent };
        self.autosave(choice, |s| &mut s.accent, window, cx);
    }

    pub(super) fn accent_controls(&self, read_only: bool, cx: &Context<'_, Self>) -> Div {
        let reset = tr(cx, "settings.accent.reset");
        let actions = h_flex()
            .w_full()
            .gap_2()
            .child(
                v_flex()
                    .text_sm()
                    .flex_shrink_0()
                    .child(tr(cx, "settings.accent"))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(hex(self.accent.rgb)),
                    ),
            )
            .child(self.swatches(read_only, cx))
            .child(
                Button::new("settings.accent.reset")
                    .rounded_full()
                    .ghost()
                    .p_0()
                    .size_8()
                    .icon(DesignIcon::RotateCcw)
                    .accessibility_label(reset)
                    .tooltip(reset)
                    .debug_selector(|| "settings.accent.reset".into())
                    .disabled(read_only || self.accent == AccentPreferences::default())
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.autosave(AccentPreferences::default(), |s| &mut s.accent, window, cx);
                    })),
            );
        let tabs = QuietTabs::segmented("accent-background")
            .tab(None, tr(cx, "settings.accent.classic"))
            .tab(None, tr(cx, "settings.accent.atmosphere"))
            .selected_index(usize::from(self.accent.atmosphere))
            .when(!read_only, |tabs| {
                tabs.on_change(cx.listener(|view, index: &usize, window, cx| {
                    let choice = AccentPreferences {
                        atmosphere: *index == 1,
                        ..view.accent
                    };
                    view.autosave(choice, |s| &mut s.accent, window, cx);
                }))
            });
        let hint = if self.accent.atmosphere {
            "settings.accent.atmosphere-hint"
        } else {
            "settings.accent.classic-hint"
        };
        let background = h_flex()
            .gap_2()
            .child(
                v_flex()
                    .min_w_0()
                    .flex_1()
                    .child(tr(cx, "settings.accent.background"))
                    .child(
                        div()
                            .text_xs()
                            .whitespace_normal()
                            .text_color(cx.theme().muted_foreground)
                            .child(tr(cx, hint)),
                    ),
            )
            .child(tabs);
        v_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .text_sm()
            .child(actions)
            .child(background)
    }

    fn swatches(&self, read_only: bool, cx: &Context<'_, Self>) -> Div {
        let selected = self.accent.rgb;
        let key = "settings.accent.custom";
        let label = tr(cx, key);
        let edit = if custom(selected) {
            swatch(key, label, selected, true, cx)
        } else {
            Button::new(key)
                .ghost()
                .accessibility_label(label)
                .tooltip(label)
                .size(px(30.))
                .p_0()
                .rounded(px(16.))
                .child(
                    h_flex()
                        .size_6()
                        .rounded_full()
                        .justify_center()
                        .border_1()
                        .border_color(cx.theme().input)
                        .child(Icon::new(DesignIcon::Plus).size_4()),
                )
        };
        h_flex()
            .flex_wrap()
            .justify_end()
            .gap_0p5()
            .flex_1()
            .min_w_0()
            .children(PRESETS.into_iter().map(|(id, value)| {
                swatch(id, tr(cx, id), value, selected == value, cx)
                    .debug_selector(move || id.into())
                    .disabled(read_only)
                    .on_click(
                        cx.listener(move |view, _, window, cx| {
                            view.choose_color(value, window, cx)
                        }),
                    )
            }))
            .child(
                edit.debug_selector(move || key.into())
                    .disabled(read_only)
                    .on_click(cx.listener(|view, _, window, cx| {
                        if !view.appearance_readonly() {
                            editor::open(view, window, cx);
                        }
                    })),
            )
    }
}

fn color([r, g, b]: [u8; 3]) -> u32 {
    u32::from_be_bytes([0, r, g, b])
}

fn hex(value: [u8; 3]) -> String {
    format!("#{:06X}", color(value))
}

fn swatch(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: [u8; 3],
    selected: bool,
    cx: &App,
) -> Button {
    let label = label.into();
    let chip = h_flex()
        .size_6()
        .rounded_full()
        .bg(rgb(color(value)))
        .justify_center()
        .when(selected, |chip| {
            let ink = Accent {
                rgb: value,
                atmosphere: false,
            }
            .swatch_ink();
            chip.child(Icon::new(DesignIcon::Check).size_4().text_color(rgb(ink)))
        });
    Button::new(id)
        .ghost()
        .p_0()
        .size(px(30.))
        .rounded(px(16.))
        .toggled(selected)
        .accessibility_label(label.clone())
        .tooltip(label)
        .child(
            h_flex()
                .size(px(30.))
                .justify_center()
                .rounded_full()
                .when(selected, |ring| {
                    ring.border_2().border_color(cx.theme().ring)
                })
                .child(chip),
        )
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/environment/accent.rs"]
mod tests;
