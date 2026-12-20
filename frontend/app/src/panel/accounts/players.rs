// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Per-player commands shared by the account menu: switch, remove and sign in again.
use super::{AccountAction, AccountSnapshot, AccountsPanel, login::Method};
use crate::i18n::{interpolate, tr};
use axlauncher_core::desktop::accounts::{Account, AccountId, AccountKey, Persistence};
use axlauncher_ui::{App, ConfirmationKind, Context, WeakEntity, Window, open_quiet_confirmation};

impl AccountsPanel {
    pub(super) fn switch_player(&mut self, key: AccountKey, cx: &mut Context<'_, Self>) {
        if self.controls_disabled()
            || self
                .snapshot
                .as_ref()
                .and_then(AccountSnapshot::selected_key)
                == Some(key)
        {
            return;
        }
        if self
            .snapshot
            .as_ref()
            .is_some_and(|s| s.other_players().any(|(other, _)| other == key))
        {
            self.change_accounts(AccountAction::SwitchPlayer(key), cx);
            return;
        }
        if !self.has_player(key) {
            return;
        }
        self.change_accounts(
            AccountAction::Select {
                launcher: key.launcher(),
                id: Some(key.id()),
            },
            cx,
        );
    }

    fn has_player(&self, key: AccountKey) -> bool {
        self.snapshot.as_ref().is_some_and(|snapshot| {
            snapshot.launcher() == key.launcher()
                && snapshot.iter().any(|account| account.id() == key.id())
        })
    }

    pub(super) fn confirm_remove(
        view: WeakEntity<Self>,
        key: AccountKey,
        title: String,
        window: &mut Window,
        cx: &mut App,
    ) {
        open_quiet_confirmation(
            window,
            cx,
            ConfirmationKind::Destructive,
            title,
            tr(cx, "accounts.remove-body"),
            (tr(cx, "accounts.offline.cancel"), tr(cx, "accounts.remove")),
            move |_, cx| {
                view.update(cx, |panel, cx| panel.remove_player(key, cx))
                    .unwrap_or_else(|error| tracing::debug!(%error,"Account center closed"));
            },
        );
    }

    fn remove_player(&mut self, key: AccountKey, cx: &mut Context<'_, Self>) {
        if self.has_player(key) && !self.controls_disabled() {
            self.change_accounts(AccountAction::Remove(key), cx);
        }
    }

    /// Signs a saved online account in again inside the account dialog.
    pub(super) fn reauthenticate(
        &mut self,
        key: AccountKey,
        server: Option<(AccountId, String)>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.has_player(key) || self.controls_disabled() {
            return;
        }
        match key.id() {
            AccountId::Microsoft(_) => {
                self.sign_in(key.launcher(), Method::Browser, Some(key.id()), cx)
            }
            AccountId::Yggdrasil { .. } => {
                self.open_third_party(key.launcher(), server, window, cx)
            }
            AccountId::Offline(_) => return,
        }
        if self.dialog_step().is_some() {
            cx.emit(super::dialog::ShowDialog);
        }
    }
}

/// The provider line under an account's name, with its saved-session state.
pub(super) fn account_detail(
    account: &Account,
    persistence: Option<Persistence>,
    cx: &App,
) -> String {
    let kind = account_provider(account, cx);
    let status = match persistence {
        Some(Persistence::SessionOnly) => tr(cx, "accounts.persistence.session"),
        Some(Persistence::SignInRequired) => tr(cx, "accounts.persistence.sign-in"),
        Some(Persistence::StoreUnavailable) => tr(cx, "accounts.persistence.unavailable"),
        _ => "",
    };
    format!("{kind}{status}")
}

fn account_provider<'a>(account: &'a Account, cx: &App) -> &'a str {
    account
        .server()
        .map_or_else(|| account_kind(account.id(), cx), |server| server.name())
}

pub(super) fn account_action_label(key: &'static str, account: &Account, cx: &App) -> String {
    interpolate(
        tr(cx, key),
        &[
            ("name", account.name()),
            ("kind", account_kind(account.id(), cx)),
        ],
    )
}

pub(super) fn account_kind(id: AccountId, cx: &App) -> &'static str {
    match id {
        AccountId::Offline(_) => tr(cx, "accounts.kind.offline"),
        AccountId::Microsoft(_) => "Microsoft",
        AccountId::Yggdrasil { .. } => tr(cx, "accounts.kind.third-party"),
    }
}
