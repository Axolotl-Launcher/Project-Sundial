// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Account controls share the same menu on Home and in the title bar.
use super::{AccountsPanel, capsule::AccountMenu, players::account_detail};
use crate::i18n::tr;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, DesignIcon, Entity, FontWeight, Icon, IntoElement,
    SurfaceLevels, div, h_flex, img, library, px, quiet_view_popover, title_account_capsule,
    title_popup_detail, v_flex,
};

/// Builds the title bar's account control; `current` marks the account center page.
pub(in crate::panel) fn account_capsule(
    panel: &Entity<AccountsPanel>,
    current: bool,
    cx: &App,
) -> Option<AnyElement> {
    account_control(
        panel,
        "account-menu",
        Anchor::TopRight,
        cx,
        move |who, open, cx| {
            title_account_capsule(who.avatar(), who.name, current || open, cx)
                .id("account-capsule")
                .debug_selector(|| "account-capsule".into())
                .cursor_pointer()
                .into_any_element()
        },
    )
}

/// Where Home shows the account switcher.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::panel) enum AccountPlacement {
    /// Enlarged in the first section's bottom row.
    Home,
    /// Compact in the bar pinned over the later sections.
    Pinned,
}

/// Builds Home's account switcher for the given placement.
pub(in crate::panel) fn account_block(
    panel: &Entity<AccountsPanel>,
    placement: AccountPlacement,
    cx: &App,
) -> Option<AnyElement> {
    let (id, anchor) = match placement {
        AccountPlacement::Home => ("home-account-menu", Anchor::BottomLeft),
        AccountPlacement::Pinned => ("pinned-account-menu", Anchor::TopRight),
    };
    account_control(panel, id, anchor, cx, move |who, _, cx| {
        let large = placement == AccountPlacement::Home;
        let size = px(if large { 56. } else { 32. });
        let portrait = h_flex()
            .size(size)
            .flex_shrink_0()
            .justify_center()
            .overflow_hidden()
            .rounded(px(if large { 12. } else { 8. }))
            .bg(SurfaceLevels::current(cx).raised)
            .child(who.avatar());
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

/// The selected account as a trigger draws it.
struct Who {
    name: String,
    detail: String,
    head: Option<std::sync::Arc<axlauncher_ui::RenderImage>>,
}

impl Who {
    fn avatar(&self) -> AnyElement {
        self.head.clone().map_or_else(
            || Icon::new(DesignIcon::UserRound).into_any_element(),
            |head| img(head).size_full().into_any_element(),
        )
    }
}

enum Trigger {
    Add,
    Choose(Who),
}

impl AccountsPanel {
    fn account_trigger(&self, cx: &App) -> Option<Trigger> {
        let snapshot = self.snapshot.as_ref()?;
        if snapshot.iter().len() == 0 && snapshot.other_players().next().is_none() {
            return Some(Trigger::Add);
        }
        let account = snapshot.selected();
        let who = Who {
            name: account
                .map_or(tr(cx, "accounts.choose"), |a| a.name())
                .to_owned(),
            detail: account
                .map(|a| account_detail(a, snapshot.persistence(a.id()), cx))
                .unwrap_or_default(),
            head: self.head(),
        };
        Some(Trigger::Choose(who))
    }
}

/// Anchors the account menu to `draw`'s trigger, or offers to add the first account.
fn account_control(
    panel: &Entity<AccountsPanel>,
    id: &'static str,
    anchor: Anchor,
    cx: &App,
    draw: impl FnOnce(Who, bool, &App) -> AnyElement + 'static,
) -> Option<AnyElement> {
    let Trigger::Choose(who) = panel.read(cx).account_trigger(cx)? else {
        let adding = panel.clone();
        return Some(
            library::button((id, 0usize), library::Tone::Subtle, cx)
                .h(px(34.))
                .icon(DesignIcon::UserPlus)
                .label(tr(cx, "accounts.offline.add"))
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
