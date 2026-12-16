// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Minecraft account management in the account center.

use axlauncher_core::desktop::accounts::LauncherId;
use axlauncher_ui::RenderImage;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, ClipboardItem, Context, DesignIcon, Disableable, Div,
    Entity, Focusable, FontWeight, Icon, Input, InputEvent, InputState, IntoElement, Label,
    SurfaceLevels, Window, div, h_flex, library, primary_button, px, v_flex,
};
use std::sync::Arc;

use crate::i18n::tr;

use super::login::{Method, Stage};
use super::{AccountAction, AccountsPanel};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ManagementStep {
    Players,
    Methods,
    Form,
}

impl ManagementStep {
    pub(super) fn scroll_id(self) -> &'static str {
        match self {
            Self::Players => "account-list",
            Self::Methods => "account-methods",
            Self::Form => "account-form",
        }
    }
}

impl AccountsPanel {
    fn open_offline_form(
        &mut self,
        launcher: LauncherId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.add_offline = Some(launcher);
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
        let uuid = self.uuid.read(cx).value().to_string();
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

    pub(super) fn management_step(&self) -> ManagementStep {
        if self.add_offline.is_some() || self.third_party.is_open() || self.login.is_some() {
            ManagementStep::Form
        } else if self.adding || self.snapshot.as_ref().is_some_and(|s| s.iter().len() == 0) {
            ManagementStep::Methods
        } else {
            ManagementStep::Players
        }
    }

    pub(super) fn management(&self, head: Option<Arc<RenderImage>>, cx: &Context<'_, Self>) -> Div {
        let Some(snapshot) = &self.snapshot else {
            return v_flex();
        };
        let step = self.management_step();
        let empty = snapshot.iter().len() == 0;
        let heading = div()
            .text_base()
            .font_weight(FontWeight::SEMIBOLD)
            .child(tr(
                cx,
                if step == ManagementStep::Players {
                    "accounts.minecraft.title"
                } else {
                    "accounts.offline.add"
                },
            ));
        let header = h_flex()
            .justify_between()
            .flex_wrap()
            .gap_2()
            .child(heading)
            .when(!empty && step != ManagementStep::Form, |row| {
                row.child(self.toggle_add(cx))
            });
        let content = match step {
            ManagementStep::Players => self.account_rows(snapshot, head, cx),
            ManagementStep::Methods => self.account_commands(snapshot.launcher(), cx),
            ManagementStep::Form => self.sign_in_form(cx),
        };
        v_flex()
            .w_full()
            .gap_3()
            .flex_shrink_0()
            .child(header)
            .child(content)
    }

    fn toggle_add(&self, cx: &Context<'_, Self>) -> Button {
        let toggle = if self.adding {
            library::button("toggle-add-account", library::Tone::Plain, cx)
                .label(tr(cx, "accounts.offline.cancel"))
        } else {
            library::button("toggle-add-account", library::Tone::Normal, cx)
                .icon(DesignIcon::Plus)
                .label(tr(cx, "accounts.offline.add"))
        };
        toggle
            .disabled(self.controls_disabled())
            .debug_selector(|| "toggle-add-account".into())
            .on_click(cx.listener(|view, _, _, cx| {
                view.adding = !view.adding;
                view.error = None;
                cx.notify();
            }))
    }

    fn sign_in_form(&self, cx: &Context<'_, Self>) -> Div {
        let (title, form) = if self.add_offline.is_some() {
            ("accounts.kind.offline", self.offline_form(cx))
        } else if self.third_party.is_open() {
            ("accounts.kind.third-party", self.render_third_party(cx))
        } else {
            ("accounts.microsoft.title", self.login_status(cx))
        };
        v_flex()
            .gap_3()
            .bg(library::surface(cx))
            .rounded(px(14.))
            .p_4()
            .child(div().font_weight(FontWeight::SEMIBOLD).child(tr(cx, title)))
            .child(form)
    }

    fn microsoft_methods(&self, launcher: LauncherId, cx: &Context<'_, Self>) -> Div {
        let disabled = self.controls_disabled();
        let sign_in = |id: &'static str, label, icon: DesignIcon, method| {
            library::button(id, library::Tone::Subtle, cx)
                .flex_1()
                .min_w(px(168.))
                .h(px(48.))
                .icon(icon)
                .label(tr(cx, label))
                .debug_selector(move || String::from(id))
                .disabled(disabled)
                .on_click(
                    cx.listener(move |view, _, _, cx| view.sign_in(launcher, method, None, cx)),
                )
        };
        let methods = h_flex()
            .w_full()
            .gap_2()
            .flex_wrap()
            .child(sign_in(
                "sign-in-microsoft",
                "accounts.microsoft.sign-in",
                DesignIcon::Globe,
                Method::Browser,
            ))
            .child(sign_in(
                "sign-in-device",
                "accounts.microsoft.device",
                DesignIcon::Monitor,
                Method::Device,
            ));
        v_flex()
            .rounded(px(16.))
            .p_4()
            .gap_4()
            .bg(library::surface(cx))
            .child(
                h_flex().gap_3().child(microsoft_mark()).child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tr(cx, "accounts.microsoft.title")),
                ),
            )
            .child(methods)
    }

    fn account_commands(&self, launcher: LauncherId, cx: &Context<'_, Self>) -> Div {
        let disabled = self.controls_disabled();
        let offline = account_method(
            "add-offline-account",
            "accounts.offline.open",
            DesignIcon::UserRound,
            cx,
        )
        .track_focus(&self.offline_trigger)
        .disabled(disabled)
        .on_click(
            cx.listener(move |view, _, window, cx| view.open_offline_form(launcher, window, cx)),
        );
        let third_party = account_method(
            "third-party-sign-in",
            "accounts.third-party.open",
            DesignIcon::Server,
            cx,
        );
        v_flex()
            .w_full()
            .gap_3()
            .child(self.microsoft_methods(launcher, cx))
            .child(offline)
            .child(self.third_party_button(launcher, third_party, cx))
    }

    fn offline_form(&self, cx: &Context<'_, Self>) -> AnyElement {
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
            .child(Label::new(tr(cx, "accounts.offline.uuid")).text_sm())
            .child(
                Input::new(&self.uuid)
                    .id("saved-offline-uuid")
                    .aria_label(tr(cx, "accounts.offline.uuid"))
                    .w_full(),
            )
            .child(
                h_flex()
                    .justify_end()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        primary_button("save-offline-account", self.is_busy(), cx)
                            .label(tr(cx, "accounts.offline.add"))
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.submit_offline_form(window, cx)
                            })),
                    )
                    .child(
                        library::button("cancel-offline-account", library::Tone::Plain, cx)
                            .debug_selector(|| "cancel-offline-account".into())
                            .label(tr(cx, "accounts.offline.cancel"))
                            .disabled(self.is_busy())
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.close_offline_form(window, cx)
                            })),
                    ),
            )
            .into_any_element()
    }

    fn login_status(&self, cx: &Context<'_, Self>) -> AnyElement {
        let attempt = self.login.as_ref().expect("sign-in in progress");
        let starting = tr(cx, "accounts.microsoft.starting");
        let controls = if attempt.cancellation.0.is_saving() {
            Label::new(tr(cx, "accounts.status.saving")).into_any_element()
        } else {
            match &attempt.stage {
                Stage::Starting => Label::new(starting).into_any_element(),
                Stage::Browser { url } => h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(Label::new(tr(cx, "accounts.microsoft.continue-browser")))
                    .child(Self::open_browser(url, cx))
                    .into_any_element(),
                Stage::Device { url, code } => Self::device_controls(url, code, cx),
            }
        };
        h_flex()
            .gap_2()
            .flex_wrap()
            .child(controls)
            .child(
                Button::new("cancel-sign-in")
                    .label(tr(cx, "accounts.microsoft.cancel"))
                    .disabled(!attempt.cancellation.0.is_pending())
                    .on_click(cx.listener(|view, _, _, cx| view.cancel_sign_in(cx))),
            )
            .into_any_element()
    }
    fn device_controls(url: &str, code: &str, cx: &Context<'_, Self>) -> AnyElement {
        let code_to_copy = code.to_owned();
        h_flex()
            .flex_wrap()
            .gap_2()
            .child(Label::new(crate::i18n::interpolate(
                tr(cx, "accounts.microsoft.code"),
                &[("code", code)],
            )))
            .child(
                Button::new("copy-device-code")
                    .label(tr(cx, "accounts.microsoft.copy-code"))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(code_to_copy.clone()));
                    })),
            )
            .child(Self::open_browser(url, cx))
            .into_any_element()
    }

    fn open_browser(url: &str, cx: &Context<'_, Self>) -> Button {
        let url = url.to_owned();
        Button::new("open-sign-in-browser")
            .label(tr(cx, "accounts.microsoft.open-browser"))
            .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url)))
    }
}

fn microsoft_mark() -> Div {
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

fn account_method(id: &'static str, label: &'static str, icon: DesignIcon, cx: &App) -> Button {
    let content = h_flex()
        .w_full()
        .gap_3()
        .child(
            h_flex()
                .justify_center()
                .size(px(36.))
                .rounded(px(10.))
                .bg(SurfaceLevels::current(cx).raised)
                .child(Icon::new(icon).size(px(19.))),
        )
        .child(div().flex_1().truncate().child(tr(cx, label)))
        .child(Icon::new(DesignIcon::ChevronRight).text_color(cx.theme().muted_foreground));
    library::button(id, library::Tone::Plain, cx)
        .w_full()
        .h(px(66.))
        .px_4()
        .rounded(px(14.))
        .bg(library::surface(cx))
        .debug_selector(move || id.into())
        .accessibility_label(tr(cx, label))
        .child(content)
}
