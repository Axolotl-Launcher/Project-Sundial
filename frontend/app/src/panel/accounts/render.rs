// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The steps of the add-account dialog: sign-in methods and their forms.

use axlauncher_core::desktop::accounts::LauncherId;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, ClipboardItem, Context, DesignIcon, Disableable, Div,
    Entity, Focusable, FontWeight, Icon, Input, InputEvent, InputState, IntoElement, Label,
    QuietSwitch, SurfaceLevels, Window, div, h_flex, library, primary_button, px, v_flex,
};

use crate::i18n::tr;

use super::login::{Method, Stage};
use super::{AccountAction, AccountsPanel};

/// What the add-account dialog is showing.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::panel) enum DialogStep {
    Methods,
    Microsoft,
    ThirdParty,
    Offline,
}

impl DialogStep {
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::Methods => "accounts.offline.add",
            Self::Microsoft => "accounts.microsoft.title",
            Self::ThirdParty => "accounts.third-party.title",
            Self::Offline => "accounts.offline.title",
        }
    }
}

impl AccountsPanel {
    /// The dialog's current step, or none while no sign-in surface is open.
    pub(in crate::panel) fn dialog_step(&self) -> Option<DialogStep> {
        if self.add_offline.is_some() {
            Some(DialogStep::Offline)
        } else if self.third_party.is_open() {
            Some(DialogStep::ThirdParty)
        } else if self.login.is_some() {
            Some(DialogStep::Microsoft)
        } else {
            self.adding.then_some(DialogStep::Methods)
        }
    }

    fn open_offline_form(
        &mut self,
        launcher: LauncherId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.add_offline = Some(launcher);
        self.custom_uuid = false;
        for input in [&self.name, &self.uuid] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.name.read(cx).focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    pub(super) fn close_offline_form(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.offline_scope.contains_focused(window, cx) {
            self.offline_trigger.focus(window, cx);
        }
        self.add_offline = None;
        self.error = None;
        cx.notify();
    }

    fn submit_offline_form(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let Some(launcher) = self.add_offline else {
            return;
        };
        if self.is_busy() {
            return;
        }
        let name = self.name.read(cx).value().to_string();
        let uuid = if self.custom_uuid {
            self.uuid.read(cx).value().to_string()
        } else {
            String::new()
        };
        self.start_account_action(
            AccountAction::AddOffline {
                launcher,
                name,
                uuid,
            },
            Some(window),
            cx,
        );
    }

    pub(super) fn offline_form_input(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.add_offline.is_some()
            && matches!(
                event,
                InputEvent::PressEnter {
                    secondary: false,
                    shift: false
                }
            )
        {
            self.submit_offline_form(window, cx);
        }
    }

    pub(super) fn methods(&self, launcher: LauncherId, cx: &Context<'_, Self>) -> AnyElement {
        let disabled = self.service.is_none() || self.is_busy();
        let microsoft =
            method_tile("add-microsoft-account", microsoft_mark(), cx)
                .label_text(tr(cx, "accounts.microsoft.account"), cx)
                .disabled(disabled)
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.sign_in(launcher, Method::Browser, None, cx)
                }));
        let third_party =
            method_tile(
                "third-party-sign-in",
                Icon::new(DesignIcon::Globe).size(px(24.)),
                cx,
            )
            .label_text(tr(cx, "accounts.third-party.account"), cx)
            .track_focus(&self.third_party_trigger())
            .disabled(disabled)
            .on_click(cx.listener(move |view, _, window, cx| {
                view.open_third_party(launcher, None, window, cx)
            }));
        let offline = method_tile(
            "add-offline-account",
            Icon::new(DesignIcon::UserRound).size(px(24.)),
            cx,
        )
        .label_text(tr(cx, "accounts.offline.account"), cx)
        .track_focus(&self.offline_trigger)
        .disabled(disabled)
        .on_click(
            cx.listener(move |view, _, window, cx| view.open_offline_form(launcher, window, cx)),
        );
        h_flex()
            .id("account-methods")
            .debug_selector(|| "account-methods".into())
            .w_full()
            .gap_3()
            .flex_wrap()
            .child(microsoft)
            .child(third_party)
            .child(offline)
            .into_any_element()
    }

    pub(super) fn offline_form(&self, cx: &Context<'_, Self>) -> AnyElement {
        let label = tr(cx, "accounts.offline.custom-uuid");
        let switch = QuietSwitch::new("custom-uuid", label, self.custom_uuid)
            .hide_label()
            .on_change(cx.listener(|view, enabled, _, cx| {
                view.custom_uuid = *enabled;
                cx.notify();
            }));
        let toggle = h_flex()
            .justify_between()
            .child(Label::new(label))
            .child(switch);
        v_flex()
            .track_focus(&self.offline_scope)
            .gap_2()
            .child(Label::new(tr(cx, "accounts.offline.player-name")).text_sm())
            .child(
                Input::new(&self.name)
                    .id("saved-offline-name")
                    .aria_label(tr(cx, "accounts.offline.player-name"))
                    .w_full(),
            )
            .child(div().pt_2().child(toggle))
            .when(self.custom_uuid, |form| {
                form.child(Label::new(tr(cx, "accounts.offline.uuid")).text_sm())
                    .child(
                        Input::new(&self.uuid)
                            .id("saved-offline-uuid")
                            .aria_label(tr(cx, "accounts.offline.uuid"))
                            .w_full(),
                    )
            })
            .child(
                h_flex()
                    .pt_3()
                    .justify_end()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        library::button("cancel-offline-account", library::Tone::Normal, cx)
                            .debug_selector(|| "cancel-offline-account".into())
                            .label(tr(cx, "accounts.offline.cancel"))
                            .disabled(self.is_busy())
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.close_offline_form(window, cx)
                            })),
                    )
                    .child(
                        primary_button("save-offline-account", self.is_busy(), cx)
                            .label(tr(cx, "accounts.offline.create"))
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.submit_offline_form(window, cx)
                            })),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn microsoft_form(&self, cx: &Context<'_, Self>) -> AnyElement {
        let Some(attempt) = &self.login else {
            return div().into_any_element();
        };
        let pending = attempt.cancellation.0.is_pending();
        let mut methods = library::track(cx).w_full();
        for (key, method) in [
            ("accounts.microsoft.sign-in", Method::Browser),
            ("accounts.microsoft.device", Method::Device),
        ] {
            methods = methods.child(
                library::choice(key, attempt.method == method, cx)
                    .flex_1()
                    .h(px(34.))
                    .label(tr(cx, key))
                    .debug_selector(move || key.into())
                    .disabled(!pending)
                    .on_click(cx.listener(move |view, _, _, cx| view.switch_method(method, cx))),
            );
        }
        let (status, url) = if attempt.cancellation.0.is_saving() {
            (status_line("accounts.status.saving", cx), None)
        } else {
            match &attempt.stage {
                Stage::Starting => (status_line("accounts.microsoft.starting", cx), None),
                Stage::Browser { url } => (
                    status_line("accounts.microsoft.continue-browser", cx),
                    Some(url.clone()),
                ),
                Stage::Device { url, code } => (device_code(code, cx), Some(url.clone())),
            }
        };
        let cancel = library::button("cancel-sign-in", library::Tone::Normal, cx)
            .label(tr(cx, "accounts.microsoft.cancel"))
            .disabled(!pending)
            .on_click(cx.listener(|view, _, _, cx| view.cancel_sign_in(cx)));
        v_flex()
            .gap_4()
            .child(methods)
            .child(status)
            .child(
                h_flex()
                    .justify_end()
                    .flex_wrap()
                    .gap_2()
                    .child(cancel)
                    .children(url.map(|url| open_browser(url, cx))),
            )
            .into_any_element()
    }
}

fn status_line(key: &'static str, cx: &App) -> Div {
    h_flex()
        .w_full()
        .min_h(px(112.))
        .justify_center()
        .rounded(px(16.))
        .bg(SurfaceLevels::current(cx).floor)
        .text_color(cx.theme().muted_foreground)
        .child(tr(cx, key))
}

fn device_code(code: &str, cx: &Context<'_, AccountsPanel>) -> Div {
    let copied = code.to_owned();
    let copy = library::button("copy-device-code", library::Tone::Normal, cx)
        .icon(DesignIcon::Copy)
        .label(tr(cx, "accounts.microsoft.copy-code"))
        .on_click(cx.listener(move |_, _, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
        }));
    h_flex()
        .w_full()
        .min_h(px(112.))
        .px_6()
        .gap_3()
        .justify_between()
        .flex_wrap()
        .rounded(px(16.))
        .bg(SurfaceLevels::current(cx).floor)
        .child(
            v_flex()
                .gap_1()
                .child(
                    Label::new(tr(cx, "accounts.microsoft.code-label"))
                        .text_sm()
                        .text_color(cx.theme().muted_foreground),
                )
                .child(
                    div()
                        .text_size(px(38.))
                        .line_height(px(50.))
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .child(code.to_owned()),
                ),
        )
        .child(copy)
}

fn open_browser(url: String, cx: &Context<'_, AccountsPanel>) -> Button {
    primary_button("open-sign-in-browser", false, cx)
        .label(tr(cx, "accounts.microsoft.open-browser"))
        .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url)))
}

pub(super) fn microsoft_mark() -> Div {
    let row = |colors: [u32; 2]| {
        h_flex()
            .gap(px(2.))
            .children(colors.map(|color| div().size(px(10.)).bg(axlauncher_ui::rgb(color))))
    };
    v_flex()
        .gap(px(2.))
        .child(row([0xf25022, 0x7fba00]))
        .child(row([0x00a4ef, 0xffb900]))
}

/// A sign-in method tile: an icon well above its name.
struct MethodTile {
    button: Button,
    art: AnyElement,
}

fn method_tile(id: &'static str, art: impl IntoElement, cx: &App) -> MethodTile {
    let button = library::button(id, library::Tone::Plain, cx)
        .flex_1()
        .min_w(px(132.))
        .h(px(150.))
        .rounded(px(16.))
        .bg(SurfaceLevels::current(cx).floor)
        .debug_selector(move || id.into());
    MethodTile {
        button,
        art: art.into_any_element(),
    }
}

impl MethodTile {
    fn label_text(self, label: &'static str, cx: &App) -> Button {
        let well = h_flex()
            .justify_center()
            .size(px(56.))
            .rounded(px(14.))
            .bg(SurfaceLevels::current(cx).raised)
            .text_color(cx.theme().foreground)
            .child(self.art);
        let content = v_flex().items_center().gap_4().child(well).child(
            div()
                .text_color(cx.theme().foreground)
                .font_weight(FontWeight::BOLD)
                .child(label),
        );
        self.button.accessibility_label(label).child(content)
    }
}
