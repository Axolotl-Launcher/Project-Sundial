// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Local draft for the room controlled by the desktop session.
use super::{Page, RootView};
use crate::event_subscriptions::PanelSubscriptions;
use crate::i18n::tr;
use crate::panel::accounts::{AccountPlacement, account_block};
use axlauncher_core::desktop::accounts::external::ConnectionId;
use axlauncher_core::desktop::events::{EventScope, EventView};
use axlauncher_core::desktop::rooms::{self, Failure, Invite, Node, Phase, Request, Snapshot};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, Button, Context, DesignIcon, Disableable, Entity,
    FontWeight, Icon, InputEvent, InputState, IntoElement, PageLayout, QuietTabs, Window, div,
    h_flex,
    library::{self, Tone, button},
    page_scroll, quiet_dropdown, text_input, v_flex,
};
use std::path::PathBuf;

mod guest;
mod helper;
mod host;
mod nodes;
mod session;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Provider {
    Terracotta,
    Sakura,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Host,
    Guest,
}

#[derive(Clone, Copy)]
enum NodeChoice {
    Invitation,
    Automatic,
    Manual(Node),
}

pub(in crate::panel) struct Form {
    subscriptions: PanelSubscriptions,
    role: Role,
    port: Entity<InputState>,
    code: Entity<InputState>,
    password: Entity<InputState>,
    invite: Option<Invite>,
    manual: bool,
    terra: Option<PathBuf>,
    frpc: Option<PathBuf>,
    candidate: NodeChoice,
    selected: Option<(ConnectionId, u32)>,
    loading_nodes: bool,
    protected: bool,
    returning: bool,
    ending: bool,
    problem: Option<Failure>,
}
impl Form {
    pub(in crate::panel) fn new(window: &mut Window, cx: &mut App) -> Self {
        Self {
            subscriptions: PanelSubscriptions::new(EventScope::System),
            role: Role::Guest,
            port: cx.new(|cx| InputState::new(window, cx).placeholder(tr(cx, "rooms.port"))),
            code: cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(true)
                    .placeholder(tr(cx, "rooms.code"))
            }),
            password: cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(true)
                    .placeholder(tr(cx, "rooms.password"))
            }),
            invite: None,
            manual: false,
            terra: None,
            frpc: None,
            candidate: NodeChoice::Invitation,
            selected: None,
            loading_nodes: false,
            protected: true,
            returning: false,
            ending: false,
            problem: None,
        }
    }

    fn observe_sakura(&mut self, current: Option<ConnectionId>) {
        if self.selected.is_some_and(|(id, _)| Some(id) != current) {
            self.selected = None;
            self.protected = true;
        }
    }
}
impl RootView {
    fn room_action(key: &'static str, primary: bool, cx: &App) -> Button {
        button(key, if primary { Tone::Primary } else { Tone::Normal }, cx).label(tr(cx, key))
    }
    fn room_note(key: &'static str, cx: &App) -> AnyElement {
        div()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(tr(cx, key))
            .into_any_element()
    }
    fn room_field(state: &Entity<InputState>, key: &'static str, cx: &App) -> AnyElement {
        v_flex()
            .w_full()
            .min_w_0()
            .gap_1()
            .text_sm()
            .child(tr(cx, key))
            .child(
                text_input(state, false, cx)
                    .id(key)
                    .aria_label(tr(cx, key))
                    .w_full(),
            )
            .into_any_element()
    }
    pub(in crate::panel) fn bind_rooms(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        for input in [&self.rooms.code, &self.rooms.password] {
            cx.subscribe_in(input, window, Self::invite_input).detach();
        }
        self.rooms
            .subscriptions
            .subscribe(&self.events, "room-changed", Self::room_changed, cx);
        let connections = self.accounts.read(cx).connections();
        cx.observe(&connections, |v, panel, cx| {
            v.rooms.observe_sakura(panel.read(cx).sakura_id());
            cx.notify();
        })
        .detach();
        if self.accounts.read(cx).desktop().is_some() {
            self.room_request(Request::Recover(rooms::Recovery::Automatic), cx);
        }
    }
    fn room_changed(&mut self, _: &EventView<rooms::Changed>, cx: &mut Context<'_, Self>) {
        let view = rooms::snapshot(&self.events);
        self.rooms.observe_room(&view);
        if self.rooms.loading_nodes && matches!(view.phase, Phase::Idle | Phase::Failed) {
            self.rooms.loading_nodes = false;
            self.select_available_node(&view, cx);
        }
        self.accounts
            .read(cx)
            .connections()
            .update(cx, |_, cx| cx.notify());
        cx.notify();
    }
    fn room_request(&mut self, request: Request, cx: &mut Context<'_, Self>) {
        self.rooms.ending = false;
        self.rooms.problem =
            rooms::start(&self.events, self.accounts.read(cx).desktop(), request).err();
        cx.notify();
    }
    pub(in crate::panel) fn room_connections(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let back =
            Self::room_action("rooms.back", false, cx).on_click(cx.listener(|v, _, window, cx| {
                v.rooms.returning = false;
                v.select_page(Page::Rooms, window, cx);
                v.load_missing_nodes(cx);
            }));
        v_flex()
            .gap_3()
            .child(self.accounts.read(cx).connections())
            .when(self.rooms.returning, |col| col.child(h_flex().child(back)))
            .into_any_element()
    }
    pub(in crate::panel) fn rooms_page(
        &self,
        window: &Window,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let view = rooms::snapshot(&self.events);
        let layout = PageLayout::new(window);
        let mut tools = h_flex().justify_end();
        let content = match view.phase {
            Phase::Preparing if !self.rooms.loading_nodes => self.room_progress(view.phase, cx),
            Phase::DownloadingTerracotta
            | Phase::DownloadingSakura
            | Phase::Opening
            | Phase::Stopping => self.room_progress(view.phase, cx),
            Phase::Active | Phase::Degraded => self.room_active(&view, cx),
            Phase::Idle | Phase::Failed | Phase::Probing | Phase::Preparing => {
                tools = tools.child(self.room_roles(cx));
                self.room_draft(&view, layout, cx)
            }
        };
        let body = layout
            .body()
            .gap_3()
            .when(view.cleanup, |col| {
                col.child(self.cleanup_notice(&view, cx))
            })
            .child(content);
        v_flex()
            .debug_selector(|| "rooms-page".into())
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(layout.header(tr(cx, "navigation.rooms"), tools, cx))
            .child(page_scroll("rooms-scroll", body))
            .into_any_element()
    }

    fn room_roles(&self, cx: &Context<'_, Self>) -> QuietTabs {
        QuietTabs::segmented("room-role")
            .tab(None, tr(cx, "rooms.guest"))
            .tab(None, tr(cx, "rooms.host"))
            .selected_index(usize::from(self.rooms.role == Role::Host))
            .on_change(cx.listener(|v, ix, w, cx| {
                v.change_role([Role::Guest, Role::Host][*ix], w, cx);
            }))
    }

    fn room_draft(
        &self,
        view: &Snapshot,
        layout: PageLayout,
        cx: &Context<'_, Self>,
    ) -> AnyElement {
        let wide = layout.content_width() >= axlauncher_ui::px(900.);
        let form = match self.rooms.role {
            Role::Host => self.host_form(view, wide, cx),
            Role::Guest => self.guest_form(view, wide, cx),
        };
        v_flex()
            .gap_3()
            .when_some(self.rooms.problem, |col, err| {
                col.child(
                    h_flex()
                        .gap_2()
                        .text_sm()
                        .text_color(cx.theme().danger)
                        .child(Icon::new(DesignIcon::CircleAlert).size_4().flex_shrink_0())
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .child(tr(cx, Self::room_error(err))),
                        ),
                )
            })
            .child(form)
            .into_any_element()
    }

    fn room_columns(left: impl IntoElement, right: impl IntoElement, wide: bool) -> AnyElement {
        if wide {
            h_flex()
                .items_start()
                .w_full()
                .gap_4()
                .child(div().flex_1().min_w_0().child(left))
                .child(div().flex_1().min_w_0().child(right))
                .into_any_element()
        } else {
            v_flex()
                .w_full()
                .gap_4()
                .child(left)
                .child(right)
                .into_any_element()
        }
    }

    fn room_progress(&self, phase: Phase, cx: &Context<'_, Self>) -> AnyElement {
        let key = match phase {
            Phase::Preparing if self.rooms.loading_nodes => "rooms.loading-nodes",
            Phase::DownloadingTerracotta => "rooms.downloading-terra",
            Phase::DownloadingSakura => "rooms.downloading-frpc",
            Phase::Opening => "rooms.opening",
            Phase::Stopping => "rooms.stopping",
            _ => "rooms.preparing",
        };
        library::preference_row(
            div().child(tr(cx, key)),
            Self::room_action("rooms.cancel", false, cx)
                .disabled(phase == Phase::Stopping)
                .on_click(cx.listener(|v, _, _, cx| {
                    rooms::stop(&v.events);
                    cx.notify();
                })),
            cx,
        )
        .into_any_element()
    }
    fn cleanup_notice(&self, view: &Snapshot, cx: &Context<'_, Self>) -> AnyElement {
        library::preference_row(
            div().flex_1().child(tr(cx, "rooms.cleanup")),
            Self::room_action("rooms.retry", false, cx)
                .disabled(!matches!(view.phase, Phase::Idle | Phase::Failed))
                .on_click(cx.listener(|v, _, _, cx| {
                    v.room_request(Request::Recover(rooms::Recovery::Retry), cx)
                })),
            cx,
        )
        .into_any_element()
    }
    fn room_instance(&self, cx: &Context<'_, Self>) -> AnyElement {
        let instance = self.instances.selected();
        let player =
            account_block(&self.accounts, AccountPlacement::Pinned, cx).unwrap_or_else(|| {
                Self::room_action("rooms.choose-player", false, cx)
                    .icon(DesignIcon::User)
                    .disabled(self.account_selection_pending(cx))
                    .on_click(cx.listener(|v, _, w, cx| v.select_page(Page::Accounts, w, cx)))
                    .into_any_element()
            });
        let trigger = Self::room_action("rooms.select", false, cx)
            .icon(DesignIcon::Boxes)
            .max_w_full()
            .min_w_0();
        let picker = if let Some(instance) = instance {
            let root = cx.weak_entity();
            let version = instance
                .game()
                .and_then(|game| game.base().or_else(|| game.version()));
            let name = version.map_or_else(
                || instance.name().to_owned(),
                |v| format!("{} · {v}", instance.name()),
            );
            quiet_dropdown(
                trigger
                    .label(name.clone())
                    .tooltip(name)
                    .dropdown_caret(true),
                Anchor::TopLeft,
                false,
                move |menu, window, cx| Self::open_picker(&root, menu, window, cx),
            )
            .into_any_element()
        } else {
            trigger
                .on_click(cx.listener(|v, _, w, cx| v.select_page(Page::Instances, w, cx)))
                .into_any_element()
        };
        h_flex()
            .flex_wrap()
            .justify_between()
            .gap_2()
            .child(picker)
            .child(player)
            .into_any_element()
    }

    fn change_role(&mut self, role: Role, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.rooms.role == role {
            return;
        }
        if self.rooms.loading_nodes || rooms::snapshot(&self.events).phase == Phase::Probing {
            rooms::stop(&self.events);
        }
        self.rooms.role = role;
        self.rooms.problem = None;
        self.rooms.invite = None;
        self.rooms.manual = false;
        self.rooms
            .code
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.rooms
            .password
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.load_missing_nodes(cx);
        cx.notify();
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/shell/rooms.rs"]
mod tests;
