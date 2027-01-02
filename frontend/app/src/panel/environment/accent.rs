// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::settings::{AccentEdit, AccentPreferences, SettingsRequest};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    Accent, ActiveTheme, App, Button, ButtonVariants, Context, DesignIcon, Disableable, Div,
    ElementId, Icon, QuietTabs, SharedString, Window, div, h_flex, px, rgb, v_flex,
};

use super::{
    RootView,
    state::{PRESETS, custom},
};
use crate::i18n::tr;

mod editor;

impl RootView {
    fn choose_color(&mut self, rgb: [u8; 3], window: &mut Window, cx: &mut Context<'_, Self>) {
        let choice = AccentPreferences { rgb, ..self.accent };
        self.autosave(
            choice,
            SettingsRequest::Accent(AccentEdit::Rgb(rgb)),
            |s| &mut s.accent,
            window,
            cx,
        );
    }

    pub(super) fn accent_controls(&self, read_only: bool, cx: &Context<'_, Self>) -> Div {
        let reset = tr(cx, "settings.accent.reset");
        let actions = h_flex()
            .border_t_1()
            .border_color(cx.theme().border)
            .py_3()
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
                    .disabled(
                        read_only
                            || (self.accent == AccentPreferences::default()
                                && !self
                                    .settings
                                    .as_ref()
                                    .is_some_and(|saved| saved.accent_needs_reset())),
                    )
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.autosave(
                            AccentPreferences::default(),
                            SettingsRequest::Accent(AccentEdit::Reset),
                            |s| &mut s.accent,
                            window,
                            cx,
                        );
                    })),
            );
        v_flex()
            .w_full()
            .min_w_0()
            .text_sm()
            .child(actions)
            .child(self.background_controls(read_only, cx))
    }

    fn background_controls(&self, read_only: bool, cx: &Context<'_, Self>) -> Div {
        let tabs = QuietTabs::segmented("accent-background")
            .tab(None, tr(cx, "settings.accent.classic"))
            .tab(None, tr(cx, "settings.accent.atmosphere"))
            .selected_index(usize::from(self.accent.atmosphere));
        let tabs = if read_only {
            tabs
        } else {
            tabs.on_change(cx.listener(Self::select_background))
        };
        let hint = if self.accent.atmosphere {
            "settings.accent.atmosphere-hint"
        } else {
            "settings.accent.classic-hint"
        };
        h_flex()
            .border_t_1()
            .border_color(cx.theme().border)
            .pt_3()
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
            .child(tabs)
    }

    fn select_background(
        &mut self,
        index: &usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let choice = AccentPreferences {
            atmosphere: *index == 1,
            ..self.accent
        };
        self.autosave(
            choice,
            SettingsRequest::Accent(AccentEdit::Atmosphere(choice.atmosphere)),
            |s| &mut s.accent,
            window,
            cx,
        );
    }

    fn open_color_editor(&self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.appearance_readonly() {
            return;
        }
        let apply =
            cx.listener(|view, value: &[u8; 3], window, cx| view.choose_color(*value, window, cx));
        editor::open(
            crate::accent_for(self.accent),
            self.recent_accents.clone(),
            apply,
            window,
            cx,
        );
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
        let presets = PRESETS.into_iter().map(|(id, value)| {
            let choose =
                cx.listener(move |view, _, window, cx| view.choose_color(value, window, cx));
            swatch(id, tr(cx, id), value, selected == value, cx)
                .debug_selector(move || id.into())
                .disabled(read_only)
                .on_click(choose)
        });
        let open = cx.listener(|view, _, window, cx| view.open_color_editor(window, cx));
        h_flex()
            .flex_wrap()
            .justify_end()
            .gap_0p5()
            .flex_1()
            .min_w_0()
            .children(presets)
            .child(
                edit.debug_selector(move || key.into())
                    .disabled(read_only)
                    .on_click(open),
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
