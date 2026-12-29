// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_ui::{QuietMenuItem, RoomMark};

/// Homepage URL of Terracotta.
const TERRACOTTA_URL: &str = "https://github.com/burningtnt/Terracotta";

impl Provider {
    fn label(self) -> &'static str {
        match self {
            Self::Terracotta => "Terracotta",
            Self::Sakura => "SakuraFrp",
        }
    }

    fn mark(self) -> RoomMark {
        match self {
            Self::Terracotta => RoomMark::Terracotta,
            Self::Sakura => RoomMark::Sakura,
        }
    }

    pub(super) fn accepts(self, invite: &Invite) -> bool {
        matches!(
            (self, invite),
            (Self::Terracotta, Invite::Terracotta { .. }) | (Self::Sakura, Invite::Sakura { .. })
        )
    }
}

impl RoomsPanel {
    pub(super) fn room_provider(&self, busy: bool, cx: &Context<'_, Self>) -> AnyElement {
        let selected = self.provider;
        let trigger = button("room-provider", Tone::Normal, cx)
            .debug_selector(|| "room-provider".into())
            .accessibility_label(format!(
                "{} · {}",
                tr(cx, "rooms.provider"),
                selected.label()
            ))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .debug_selector(|| "room-provider-mark".into())
                            .child(selected.mark().render()),
                    )
                    .child(
                        div()
                            .debug_selector(|| "room-provider-name".into())
                            .child(selected.label()),
                    )
                    .child(
                        Icon::new(DesignIcon::ChevronDown)
                            .size_4()
                            .text_color(cx.theme().muted_foreground),
                    ),
            );
        let owner = cx.weak_entity();
        quiet_dropdown(trigger, Anchor::TopRight, busy, move |menu, _, _| {
            menu.item(Self::provider_item(
                Provider::Terracotta,
                selected,
                owner.clone(),
            ))
            .item(Self::provider_item(
                Provider::Sakura,
                selected,
                owner.clone(),
            ))
        })
    }

    fn provider_item(
        provider: Provider,
        selected: Provider,
        owner: axlauncher_ui::WeakEntity<Self>,
    ) -> QuietMenuItem {
        QuietMenuItem::new(provider.label())
            .artwork(move |_| provider.mark().render().into_any_element())
            .checked(provider == selected)
            .on_click(Self::menu_action(owner, move |v, w, cx| {
                v.change_provider(provider, w, cx);
            }))
    }

    pub(super) fn terracotta_credit(cx: &App) -> AnyElement {
        let credit = tr(cx, "rooms.terracotta-credit");
        let link = button("room-terracotta-credit", Tone::Plain, cx)
            .debug_selector(|| "room-terracotta-credit".into())
            .accessibility_label(credit)
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(credit),
            )
            .on_click(|_, _, cx| cx.open_url(TERRACOTTA_URL));
        h_flex()
            .justify_center()
            .flex_shrink_0()
            .pb_2()
            .child(link)
            .into_any_element()
    }

    pub(super) fn change_provider(
        &mut self,
        provider: Provider,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.provider == provider {
            return;
        }
        self.provider = provider;
        self.protected = true;
        self.selected = None;
        self.candidate = None;
        self.reset_draft(window, cx);
    }

    pub(super) fn change_role(
        &mut self,
        role: Role,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.role == role {
            return;
        }
        self.role = role;
        self.reset_draft(window, cx);
    }

    fn reset_draft(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.node_request {
            rooms::stop(&self.events);
        }
        self.advanced = false;
        self.problem = None;
        self.clear_invite(window, cx);
        self.room_page_changed(cx);
        cx.notify();
    }
}
