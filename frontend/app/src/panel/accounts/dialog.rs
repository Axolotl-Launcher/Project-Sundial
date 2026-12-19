// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Hosts the add-account steps in a dialog that follows the panel's sign-in state.

use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Context, DesignIcon, Entity, FontWeight, IntoElement, Render,
    WeakEntity, Window, WindowExt, div, h_flex, library, open_quiet_dialog, px, v_flex,
};

use crate::i18n::tr;

use super::AccountsPanel;
use super::render::DialogStep;

const DIALOG_WIDTH: axlauncher_ui::Pixels = px(560.);
const DIALOG_RADIUS: axlauncher_ui::Pixels = px(22.);

struct AccountDialog {
    panel: Entity<AccountsPanel>,
    closed: bool,
}

impl AccountDialog {
    fn new(panel: Entity<AccountsPanel>, window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        cx.observe_in(&panel, window, Self::follow).detach();
        Self {
            panel,
            closed: false,
        }
    }

    /// Closes the dialog once the panel has no sign-in step left to show.
    fn follow(
        &mut self,
        panel: Entity<AccountsPanel>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.closed && panel.read(cx).dialog_step().is_none() {
            self.closed = true;
            window.close_dialog(cx);
        }
        cx.notify();
    }
}

impl Render for AccountDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.panel.update(cx, |panel, cx| panel.dialog_body(cx))
    }
}

fn dismiss(panel: &WeakEntity<AccountsPanel>, window: &mut Window, cx: &mut App) {
    panel
        .update(cx, |panel, cx| panel.dismiss_dialog(window, cx))
        .unwrap_or_else(|error| tracing::debug!(%error, "Account center closed"));
}

impl AccountsPanel {
    /// Opens the dialog on the sign-in method choice.
    pub(in crate::panel) fn begin_adding(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.service.is_none() || self.dialog_step().is_some() {
            return;
        }
        self.adding = true;
        self.error = None;
        self.show_dialog(window, cx);
        cx.notify();
    }

    /// Shows the dialog for a sign-in step that has just been opened.
    pub(super) fn show_dialog(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let panel = cx.entity();
        let view = cx.new(|cx| AccountDialog::new(panel, window, cx));
        let weak = cx.weak_entity();
        open_quiet_dialog(window, cx, move |dialog, _, _| {
            let dismissed = weak.clone();
            dialog
                .width(DIALOG_WIDTH)
                .rounded(DIALOG_RADIUS)
                .close_button(false)
                .child(view.clone())
                .on_close(move |_, window, cx| dismiss(&dismissed, window, cx))
        });
    }

    /// Abandons every open sign-in step so the dialog can close.
    fn dismiss_dialog(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.adding = false;
        if self.add_offline.is_some() {
            self.close_offline_form(window, cx);
        }
        if self.third_party.is_open() {
            self.cancel_third_party(window, cx);
        }
        self.cancel_sign_in(cx);
    }

    /// The back arrow: leave the open form for the method choice.
    fn dialog_back(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        match self.dialog_step() {
            Some(DialogStep::Offline) => self.close_offline_form(window, cx),
            Some(DialogStep::ThirdParty) => self.cancel_third_party(window, cx),
            Some(DialogStep::Microsoft) => self.cancel_sign_in(cx),
            Some(DialogStep::Methods) | None => (),
        }
    }

    fn dialog_body(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let Some(step) = self.dialog_step() else {
            return div().into_any_element();
        };
        let Some(launcher) = self.snapshot.as_ref().map(|snapshot| snapshot.launcher()) else {
            return div()
                .text_color(cx.theme().muted_foreground)
                .child(tr(cx, "accounts.status.loading"))
                .into_any_element();
        };
        let back = library::icon_button(
            "account-dialog-back",
            DesignIcon::ArrowLeft,
            tr(cx, "accounts.dialog.back"),
            cx,
        )
        .rounded(px(17.))
        .on_click(cx.listener(|view, _, window, cx| view.dialog_back(window, cx)));
        let close = library::icon_button(
            "account-dialog-close",
            DesignIcon::X,
            tr(cx, "accounts.dialog.close"),
            cx,
        )
        .on_click(cx.listener(|view, _, window, cx| view.dismiss_dialog(window, cx)));
        let header = h_flex()
            .gap_3()
            .when(self.adding && step != DialogStep::Methods, |row| {
                row.child(back)
            })
            .child(
                div()
                    .flex_1()
                    .text_size(px(19.))
                    .font_weight(FontWeight::BOLD)
                    .child(tr(cx, step.title())),
            )
            .child(close);
        let content = match step {
            DialogStep::Methods => self.methods(launcher, cx),
            DialogStep::Microsoft => self.microsoft_form(cx),
            DialogStep::ThirdParty => self.render_third_party(cx),
            DialogStep::Offline => self.offline_form(cx),
        };
        v_flex()
            .w_full()
            .gap_4()
            .child(header)
            .when_some(self.error.clone(), |body, error| {
                body.child(div().text_sm().text_color(cx.theme().danger).child(error))
            })
            .child(content)
            .into_any_element()
    }
}
