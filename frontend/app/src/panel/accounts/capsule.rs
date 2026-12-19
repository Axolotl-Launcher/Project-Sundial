// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The title bar's account capsule and the menu that switches and manages accounts.

use axlauncher_core::desktop::accounts::{Account, AccountId, AccountKey, Persistence};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, Context, DesignIcon, Disableable, DismissEvent, Div,
    ElementId, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, Icon, IntoElement, Render,
    SurfaceLevels, Window, div, h_flex, img, library, px, quiet_view_popover,
    title_account_capsule, title_popup, title_popup_detail, title_popup_row, v_flex,
};

use crate::i18n::tr;

use super::AccountsPanel;
use super::players::{account_action_label, account_detail, account_kind};

const MENU_WIDTH: axlauncher_ui::Pixels = px(340.);
const MENU_LIST_MAX: axlauncher_ui::Pixels = px(372.);
const AVATAR: axlauncher_ui::Pixels = px(40.);
const BADGE: axlauncher_ui::Pixels = px(18.);

/// The account center asks the shell to show its page.
pub(in crate::panel) struct OpenAccountCenter;

impl EventEmitter<OpenAccountCenter> for AccountsPanel {}

/// Builds the title bar's account control; `current` marks the account center page.
pub(in crate::panel) fn account_capsule(
    panel: &Entity<AccountsPanel>,
    current: bool,
    cx: &App,
) -> Option<AnyElement> {
    let state = panel.read(cx);
    let snapshot = state.snapshot.as_ref()?;
    let Some(account) = snapshot.selected() else {
        let adding = panel.clone();
        return Some(
            library::button("title-add-account", library::Tone::Subtle, cx)
                .h(px(34.))
                .icon(DesignIcon::UserPlus)
                .label(tr(cx, "accounts.offline.add"))
                .on_click(move |_, window, cx| {
                    adding.update(cx, |panel, cx| panel.begin_adding(window, cx));
                })
                .into_any_element(),
        );
    };
    let name = account.name().to_owned();
    let head = state.head();
    let opened = panel.clone();
    Some(quiet_view_popover(
        "account-menu",
        Anchor::TopRight,
        move |open, cx| {
            let avatar = head.map_or_else(
                || Icon::new(DesignIcon::UserRound).into_any_element(),
                |head| img(head).size_full().into_any_element(),
            );
            title_account_capsule(avatar, name, current || open, cx)
                .id("account-capsule")
                .debug_selector(|| "account-capsule".into())
                .cursor_pointer()
                .into_any_element()
        },
        move |_, cx| {
            let panel = opened.clone();
            cx.new(|cx| AccountMenu::new(panel, cx))
        },
    ))
}

struct AccountMenu {
    panel: Entity<AccountsPanel>,
    focus: FocusHandle,
}

impl EventEmitter<DismissEvent> for AccountMenu {}

impl Focusable for AccountMenu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// One row of the menu, detached from the snapshot it was read from.
struct Row {
    key: AccountKey,
    name: String,
    detail: String,
    selected: bool,
    /// Present for accounts saved under the current launcher, which can be managed here.
    managed: Option<Managed>,
}

struct Managed {
    remove_title: String,
    sign_in_required: bool,
    server: Option<(AccountId, String)>,
}

impl AccountMenu {
    fn new(panel: Entity<AccountsPanel>, cx: &mut Context<'_, Self>) -> Self {
        cx.observe(&panel, |_, _, cx| cx.notify()).detach();
        panel.update(cx, |panel, cx| panel.load_portraits(cx));
        Self {
            panel,
            focus: cx.focus_handle(),
        }
    }

    fn rows(&self, cx: &App) -> Vec<Row> {
        let Some(snapshot) = &self.panel.read(cx).snapshot else {
            return Vec::new();
        };
        let selected = snapshot.selected_key();
        let saved = snapshot.iter().map(|account| {
            let key = AccountKey::new(snapshot.launcher(), account.id());
            let persistence = snapshot.persistence(account.id());
            Row {
                key,
                name: account.name().to_owned(),
                detail: account_detail(account, persistence, cx),
                selected: selected == Some(key),
                managed: Some(managed(account, persistence, cx)),
            }
        });
        let others = snapshot.other_players().map(|(key, name)| Row {
            key,
            name: name.to_owned(),
            detail: account_kind(key.id(), cx).to_owned(),
            selected: false,
            managed: None,
        });
        saved.chain(others).collect()
    }

    fn switch(&mut self, key: AccountKey, cx: &mut Context<'_, Self>) {
        self.panel
            .update(cx, |panel, cx| panel.switch_player(key, cx));
        cx.emit(DismissEvent);
    }

    fn sign_in_button(
        &self,
        key: AccountKey,
        server: Option<(AccountId, String)>,
        disabled: bool,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        library::button(("sign-in-again", row_index(key)), library::Tone::Normal, cx)
            .h(px(28.))
            .rounded(px(8.))
            .label(tr(cx, "accounts.sign-in-again"))
            .disabled(disabled)
            .on_click(cx.listener(move |view, _, window, cx| {
                cx.stop_propagation();
                view.sign_in_again(key, server.clone(), window, cx);
            }))
            .into_any_element()
    }

    fn sign_in_again(
        &mut self,
        key: AccountKey,
        server: Option<(AccountId, String)>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        self.panel.update(cx, |panel, cx| {
            panel.reauthenticate(key, server, window, cx);
        });
        cx.emit(DismissEvent);
    }

    fn row(&self, row: Row, disabled: bool, cx: &Context<'_, Self>) -> AnyElement {
        let key = row.key;
        let group = ElementId::Name(format!("account-row:{:?}", key.id()).into());
        let portrait = self.panel.read(cx).portrait(key.id());
        let trailing = self.trailing(&row, disabled, cx);
        let identity = v_flex()
            .min_w_0()
            .flex_1()
            .child(
                div()
                    .truncate()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(row.name),
            )
            .child(title_popup_detail(row.detail, cx).truncate());
        let content = h_flex()
            .gap_3()
            .child(avatar(portrait, key.id(), cx))
            .child(identity)
            .children(trailing);
        title_popup_row(false, cx)
            .id(group.clone())
            .group(SharedGroup::name(&group))
            .py_2()
            .when(!row.selected && !disabled, |menu_row| {
                menu_row
                    .cursor_pointer()
                    .on_click(cx.listener(move |view, _, _, cx| view.switch(key, cx)))
            })
            .child(content)
            .into_any_element()
    }

    /// The row's end control: the current mark, a sign-in prompt or the remove action.
    fn trailing(&self, row: &Row, disabled: bool, cx: &Context<'_, Self>) -> Option<AnyElement> {
        let key = row.key;
        if row.selected {
            let check = Icon::new(DesignIcon::Check)
                .size(px(18.))
                .text_color(cx.theme().primary);
            return Some(div().pr_2().child(check).into_any_element());
        }
        let managed = row.managed.as_ref()?;
        if managed.sign_in_required && key.id().is_online() {
            return Some(self.sign_in_button(key, managed.server.clone(), disabled, cx));
        }
        let title = managed.remove_title.clone();
        let panel = self.panel.downgrade();
        let group = ElementId::Name(format!("account-row:{:?}", key.id()).into());
        let remove = library::icon_button(
            "remove-account",
            DesignIcon::Trash,
            tr(cx, "accounts.remove"),
            cx,
        )
        .disabled(disabled)
        .on_click(cx.listener(move |_, _, window, cx| {
            cx.stop_propagation();
            AccountsPanel::confirm_remove(panel.clone(), key, title.clone(), window, cx);
            cx.emit(DismissEvent);
        }));
        Some(
            div()
                .invisible()
                .group_hover(SharedGroup::name(&group), |style| style.visible())
                .child(remove)
                .into_any_element(),
        )
    }

    fn command(
        &self,
        id: &'static str,
        icon: DesignIcon,
        label: &'static str,
        cx: &Context<'_, Self>,
    ) -> axlauncher_ui::Stateful<Div> {
        title_popup_row(false, cx)
            .id(id)
            .debug_selector(move || id.into())
            .cursor_pointer()
            .child(
                h_flex()
                    .gap_4()
                    .pl_1()
                    .child(Icon::new(icon).size(px(18.)))
                    .child(div().text_size(px(15.)).child(tr(cx, label))),
            )
    }
}

/// Names the hover group of one menu row.
struct SharedGroup;

impl SharedGroup {
    fn name(id: &ElementId) -> axlauncher_ui::SharedString {
        format!("{id:?}").into()
    }
}

fn row_index(key: AccountKey) -> usize {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    format!("{:?}", key.id()).hash(&mut hasher);
    hasher.finish() as usize
}

fn managed(account: &Account, persistence: Option<Persistence>, cx: &App) -> Managed {
    Managed {
        remove_title: account_action_label("accounts.remove-name", account, cx),
        sign_in_required: persistence == Some(Persistence::SignInRequired),
        server: account
            .server()
            .map(|server| (account.id(), server.url().to_owned())),
    }
}

/// The account's head with a badge naming where the account comes from.
fn avatar(
    head: Option<std::sync::Arc<axlauncher_ui::RenderImage>>,
    id: AccountId,
    cx: &App,
) -> Div {
    let surfaces = SurfaceLevels::current(cx);
    let badge = match id {
        AccountId::Microsoft(_) => microsoft_badge(),
        AccountId::Offline(_) => Icon::new(DesignIcon::UserRound)
            .size(px(11.))
            .into_any_element(),
        AccountId::Yggdrasil { .. } => Icon::new(DesignIcon::Globe)
            .size(px(11.))
            .into_any_element(),
    };
    div()
        .relative()
        .size(AVATAR)
        .flex_shrink_0()
        .child(
            h_flex()
                .size_full()
                .justify_center()
                .overflow_hidden()
                .rounded(px(10.))
                .bg(surfaces.raised)
                .children(head.map(|head| img(head).size_full())),
        )
        .child(
            h_flex()
                .absolute()
                .right(px(-4.))
                .bottom(px(-4.))
                .size(BADGE)
                .justify_center()
                .rounded_full()
                .bg(surfaces.card)
                .text_color(cx.theme().muted_foreground)
                .child(badge),
        )
}

fn microsoft_badge() -> AnyElement {
    let row = |colors: [u32; 2]| {
        h_flex()
            .gap(px(1.))
            .children(colors.map(|color| div().size(px(4.)).bg(axlauncher_ui::rgb(color))))
    };
    v_flex()
        .gap(px(1.))
        .child(row([0xf25022, 0x7fba00]))
        .child(row([0x00a4ef, 0xffb900]))
        .into_any_element()
}

impl Render for AccountMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let disabled = self.panel.read(cx).controls_disabled();
        let rows: Vec<_> = self
            .rows(cx)
            .into_iter()
            .map(|row| self.row(row, disabled, cx))
            .collect();
        let add = self
            .command(
                "menu-add-account",
                DesignIcon::Plus,
                "accounts.offline.add",
                cx,
            )
            .on_click(cx.listener(|view, _, window, cx| {
                view.panel
                    .update(cx, |panel, cx| panel.begin_adding(window, cx));
                cx.emit(DismissEvent);
            }));
        let center = self
            .command(
                "menu-account-center",
                DesignIcon::Shirt,
                "accounts.center",
                cx,
            )
            .on_click(cx.listener(|view, _, _, cx| {
                view.panel.update(cx, |_, cx| cx.emit(OpenAccountCenter));
                cx.emit(DismissEvent);
            }));
        title_popup(MENU_WIDTH, cx)
            .track_focus(&self.focus)
            .child(
                v_flex()
                    .id("account-menu-list")
                    .max_h(MENU_LIST_MAX)
                    .overflow_y_scroll()
                    .gap_0p5()
                    .children(rows),
            )
            .child(div().mx_2().my_1().h_px().bg(cx.theme().border))
            .child(add)
            .child(center)
    }
}
