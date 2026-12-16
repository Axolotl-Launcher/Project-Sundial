// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Minecraft account rows and their per-player commands.
use super::{AccountAction, AccountSnapshot, AccountsPanel, login::Method};
use crate::i18n::{interpolate, tr};
use axlauncher_core::desktop::accounts::{Account, AccountId, AccountKey, Persistence};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, ConfirmationKind, Context, DesignIcon, Disableable, Div,
    ElementId, FontWeight, Icon, IntoElement, QuietMenu, QuietMenuItem, RenderImage, SurfaceLevels,
    WeakEntity, Window, div, h_flex, img,
    library::{self, Tone},
    open_quiet_confirmation, px, quiet_dropdown, v_flex,
};
use std::sync::Arc;

impl AccountsPanel {
    pub(super) fn account_rows(
        &self,
        snapshot: &AccountSnapshot,
        head: Option<Arc<RenderImage>>,
        cx: &Context<'_, Self>,
    ) -> Div {
        let mut list = v_flex().w_full().gap_2();
        for account in snapshot.iter() {
            let key = AccountKey::new(snapshot.launcher(), account.id());
            let selected = snapshot.selected_key() == Some(key);
            let portrait = Self::portrait(account, head.clone().filter(|_| selected), cx);
            let detail = account_detail(account, snapshot.persistence(account.id()), cx);

            let row = h_flex()
                .w_full()
                .min_w_0()
                .flex_shrink_0()
                .pr_2()
                .rounded(px(14.))
                .bg(row_surface(selected, cx))
                .child(self.player_button(key, account, detail, selected, portrait, cx))
                .child(self.player_menu(key, account, cx));
            list = list.child(row);
        }
        list
    }

    fn player_button(
        &self,
        key: AccountKey,
        account: &Account,
        detail: String,
        selected: bool,
        portrait: AnyElement,
        cx: &Context<'_, Self>,
    ) -> axlauncher_ui::Button {
        let levels = SurfaceLevels::current(cx);
        let label = format!("{} · {detail}", account.name());
        let action = if selected {
            interpolate(tr(cx, "accounts.selected"), &[("account", &label)])
        } else {
            account_action_label("accounts.use-name", account, cx)
        };
        let identity = v_flex()
            .min_w_0()
            .flex_1()
            .gap_1()
            .items_start()
            .child(
                div()
                    .w_full()
                    .truncate()
                    .text_color(cx.theme().foreground)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(account.name().to_owned()),
            )
            .child(
                div()
                    .w_full()
                    .truncate()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(detail),
            );
        let content = h_flex()
            .w_full()
            .min_w_0()
            .gap_3()
            .child(portrait)
            .child(identity)
            .when(selected, |row| {
                row.child(
                    Icon::new(DesignIcon::Check)
                        .size(px(18.))
                        .text_color(levels.accent_text),
                )
            });
        library::button(account_element("select-account", key), Tone::Plain, cx)
            .min_w_0()
            .flex_1()
            .h(px(68.))
            .rounded(px(12.))
            .accessibility_label(action)
            .tooltip(label)
            .toggled(selected)
            .disabled(self.controls_disabled())
            .child(content)
            .on_click(cx.listener(move |view, _, _, cx| view.switch_player(key, cx)))
    }

    fn portrait(account: &Account, head: Option<Arc<RenderImage>>, cx: &App) -> AnyElement {
        if let Some(head) = head {
            return img(head)
                .size(px(38.))
                .rounded(px(8.))
                .flex_shrink_0()
                .into_any_element();
        }
        let icon = match account.id() {
            AccountId::Offline(_) => DesignIcon::UserRound,
            AccountId::Microsoft(_) => DesignIcon::Globe,
            AccountId::Yggdrasil { .. } => DesignIcon::Server,
        };
        h_flex()
            .size(px(38.))
            .flex_shrink_0()
            .justify_center()
            .rounded(px(8.))
            .bg(SurfaceLevels::current(cx).raised)
            .child(Icon::new(icon).size(px(19.)))
            .into_any_element()
    }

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

    fn player_menu(
        &self,
        key: AccountKey,
        account: &Account,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let more = interpolate(tr(cx, "accounts.more"), &[("name", account.name())]);
        let trigger = library::button(account_element("player-actions", key), Tone::Plain, cx)
            .icon(DesignIcon::Ellipsis)
            .icon_size(px(18.))
            .size(px(36.))
            .px_0()
            .flex_shrink_0()
            .tooltip(more.clone())
            .accessibility_label(more);
        let panel = cx.weak_entity();
        let server = account.server().map(|s| (key.id(), s.url().to_owned()));
        let title = account_action_label("accounts.remove-name", account, cx);
        quiet_dropdown(
            trigger,
            Anchor::TopRight,
            self.controls_disabled(),
            move |menu, _, cx| {
                Self::player_actions(menu, key, server.clone(), title.clone(), panel.clone(), cx)
            },
        )
    }

    fn player_actions(
        mut menu: QuietMenu,
        key: AccountKey,
        server: Option<(AccountId, String)>,
        title: String,
        view: WeakEntity<Self>,
        cx: &App,
    ) -> QuietMenu {
        if let Some(item) = Self::reauth_item(key, server, view.clone(), cx) {
            menu = menu.item(item).separator();
        }
        menu.item(
            QuietMenuItem::new(tr(cx, "accounts.remove"))
                .icon(DesignIcon::Trash)
                .danger(true)
                .on_click(move |window, cx| {
                    Self::confirm_remove(view.clone(), key, title.clone(), window, cx)
                }),
        )
    }

    fn reauth_item(
        key: AccountKey,
        server: Option<(AccountId, String)>,
        view: WeakEntity<Self>,
        cx: &App,
    ) -> Option<QuietMenuItem> {
        if !key.id().is_online() {
            return None;
        }
        Some(
            QuietMenuItem::new(tr(cx, "accounts.reauthenticate"))
                .icon(DesignIcon::RefreshCw)
                .on_click(move |window, cx| {
                    Self::reauthenticate_player(&view, key, server.clone(), window, cx);
                }),
        )
    }

    fn confirm_remove(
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

    fn reauthenticate_player(
        view: &WeakEntity<Self>,
        key: AccountKey,
        server: Option<(AccountId, String)>,
        window: &mut Window,
        cx: &mut App,
    ) {
        view.update(cx, |panel, cx| {
            panel.reauthenticate(key, server, window, cx)
        })
        .unwrap_or_else(|error| tracing::debug!(%error,"Account center closed"));
    }

    fn reauthenticate(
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
            AccountId::Offline(_) => (),
        }
    }
}

pub(super) fn account_label(
    account: &Account,
    persistence: Option<Persistence>,
    cx: &App,
) -> String {
    format!(
        "{} · {}",
        account.name(),
        account_detail(account, persistence, cx)
    )
}

fn account_detail(account: &Account, persistence: Option<Persistence>, cx: &App) -> String {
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

fn account_action_label(key: &'static str, account: &Account, cx: &App) -> String {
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

fn row_surface(selected: bool, cx: &App) -> axlauncher_ui::Hsla {
    if selected {
        SurfaceLevels::current(cx).accent_soft
    } else {
        library::surface(cx)
    }
}

fn account_element(role: &str, key: AccountKey) -> ElementId {
    ElementId::Name(format!("{role}:{}:{:?}", key.launcher(), key.id()).into())
}
