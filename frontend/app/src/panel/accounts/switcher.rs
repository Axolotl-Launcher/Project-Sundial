// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{AccountsPanel, capsule::AccountMenu, players::account_detail};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, Button, ButtonVariants, DesignIcon, Entity, FontWeight,
    Icon, IntoElement, NavigationFrame, Pixels, SurfaceLevels, TitleAccount, Window, div, h_flex,
    img, library, px, quiet_view_popover, title_account_capsule, title_popup_detail, v_flex,
};

pub(in crate::panel) fn account_capsule(
    panel: &Entity<AccountsPanel>,
    current: bool,
    frame: NavigationFrame,
    cx: &App,
) -> Option<AnyElement> {
    account_control(
        panel,
        "account-menu",
        Anchor::TopRight,
        None,
        cx,
        move |who, open, _| {
            title_account_capsule(
                who.avatar(TitleAccount::AVATAR_RADIUS),
                who.name,
                current,
                open,
                frame,
            )
        },
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::panel) enum AccountPlacement {
    Home,
    Pinned,
}

pub(in crate::panel) fn account_block(
    panel: &Entity<AccountsPanel>,
    placement: AccountPlacement,
    cx: &App,
) -> Option<AnyElement> {
    let (id, anchor) = match placement {
        AccountPlacement::Home => ("home-account-menu", Anchor::BottomLeft),
        AccountPlacement::Pinned => ("pinned-account-menu", Anchor::TopRight),
    };
    account_control(panel, id, anchor, Some(placement), cx, move |who, _, cx| {
        let large = placement != AccountPlacement::Pinned;
        let radius = px(if large { 28. } else { 16. });
        let portrait = portrait(who.avatar(radius), large, cx);
        let name = h_flex()
            .gap_2()
            .child(
                div()
                    .max_w(px(180.))
                    .truncate()
                    .text_size(px(if large { 20. } else { 15. }))
                    .font_weight(FontWeight::BOLD)
                    .child(who.name),
            )
            .child(
                Icon::new(DesignIcon::ChevronDown)
                    .size(px(16.))
                    .text_color(cx.theme().muted_foreground),
            );
        let detail = large.then(|| title_popup_detail(who.detail, cx));
        h_flex()
            .id(id)
            .debug_selector(move || id.into())
            .cursor_pointer()
            .gap_3()
            .child(portrait)
            .child(v_flex().child(name).children(detail))
            .into_any_element()
    })
}

struct Who {
    name: String,
    detail: String,
    head: Option<std::sync::Arc<axlauncher_ui::RenderImage>>,
}

impl Who {
    fn avatar(&self, radius: Pixels) -> AnyElement {
        self.head.clone().map_or_else(
            || Icon::new(DesignIcon::UserRound).into_any_element(),
            |head| img(head).size_full().rounded(radius).into_any_element(),
        )
    }
}

fn portrait(art: AnyElement, large: bool, cx: &App) -> axlauncher_ui::Div {
    h_flex()
        .size(px(if large { 56. } else { 32. }))
        .flex_shrink_0()
        .justify_center()
        .overflow_hidden()
        .rounded(px(if large { 28. } else { 16. }))
        .bg(SurfaceLevels::current(cx).raised)
        .child(art)
}

fn add_account_button(id: &'static str, cx: &App) -> Button {
    let label = tr(cx, "accounts.offline.add");
    let hover = cx.theme().secondary_hover;
    let art = Icon::new(DesignIcon::UserPlus)
        .size(px(25.))
        .text_color(cx.theme().sidebar_foreground);
    let text = v_flex()
        .items_start()
        .child(
            div()
                .text_size(px(18.))
                .font_weight(FontWeight::BOLD)
                .child(label),
        )
        .child(title_popup_detail(tr(cx, "accounts.home.no-account"), cx));
    Button::new((id, 0usize))
        .custom(axlauncher_ui::kit::component::button::ButtonCustomVariant::new(cx))
        .p_0()
        .h(px(56.))
        .rounded(px(12.))
        .debug_selector(|| "home-add-account".into())
        .accessibility_label(label)
        .child(
            h_flex()
                .group("home-add-account")
                .cursor_pointer()
                .gap_3()
                .child(
                    portrait(art.into_any_element(), true, cx)
                        .group_hover("home-add-account", move |style| style.bg(hover)),
                )
                .child(text),
        )
}

enum Trigger {
    Add,
    Choose(Who),
}

impl AccountsPanel {
    pub(in crate::panel) fn title_account(
        &self,
        cx: &App,
        window: &Window,
    ) -> Option<TitleAccount> {
        let snapshot = self.snapshot.as_ref()?;
        Some(match snapshot.selected() {
            Some(account) => TitleAccount::player(account.name(), window),
            None if snapshot.iter().len() == 0 => TitleAccount::add(
                tr(cx, "accounts.offline.add"),
                library::icon_label_inset(),
                window,
            ),
            None => TitleAccount::choose(tr(cx, "accounts.choose"), window),
        })
    }

    fn account_trigger(&self, cx: &App) -> Option<Trigger> {
        let snapshot = self.snapshot.as_ref()?;
        if snapshot.iter().len() == 0 {
            return Some(Trigger::Add);
        }
        let account = snapshot.selected();
        let who = Who {
            name: account
                .map_or(tr(cx, "accounts.choose"), |a| a.name())
                .to_owned(),
            detail: account
                .map(|a| account_detail(a, snapshot.persistence(a.key()), cx))
                .unwrap_or_default(),
            head: self.head(),
        };
        Some(Trigger::Choose(who))
    }
}

fn account_add_trigger(id: &'static str, placement: Option<AccountPlacement>, cx: &App) -> Button {
    let tone = match placement {
        Some(AccountPlacement::Home) => return add_account_button(id, cx),
        Some(_) => library::Tone::Subtle,
        None => library::Tone::Chrome,
    };
    library::button((id, 0usize), tone, cx)
        .debug_selector(|| "account-capsule".into())
        .h(px(34.))
        .icon(DesignIcon::UserPlus)
        .label(tr(cx, "accounts.offline.add"))
}

fn account_control(
    panel: &Entity<AccountsPanel>,
    id: &'static str,
    anchor: Anchor,
    placement: Option<AccountPlacement>,
    cx: &App,
    draw: impl FnOnce(Who, bool, &App) -> AnyElement + 'static,
) -> Option<AnyElement> {
    let Trigger::Choose(who) = panel.read(cx).account_trigger(cx)? else {
        let adding = panel.clone();
        let button = account_add_trigger(id, placement, cx);
        return Some(
            button
                .on_click(move |_, _, cx| {
                    adding.update(cx, |panel, cx| panel.begin_adding(cx));
                })
                .into_any_element(),
        );
    };
    let opened = panel.clone();
    Some(quiet_view_popover(
        id,
        anchor,
        move |open, cx| draw(who, open, cx),
        move |_, cx| {
            let panel = opened.clone();
            cx.new(|cx| AccountMenu::new(panel, cx))
        },
    ))
}
