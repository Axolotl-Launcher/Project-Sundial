// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::event_subscriptions::PanelSubscriptions;
use crate::i18n::tr;
use crate::panel::accounts::AccountsPanel;
use axlauncher_core::desktop::accounts::external::ConnectionId;
use axlauncher_core::desktop::events::{DesktopEvents, EventScope, EventView};
use axlauncher_core::desktop::rooms::{self, Failure, Invite, Node, Phase, Request, Snapshot};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, AnyWindowHandle, App, AppContext, Button, Context, DesignIcon,
    Disableable, Entity, FontWeight, Icon, InputEvent, InputState, IntoElement, PageLayout,
    QuietTabs, ScrollHandle, Window, div, h_flex,
    library::{self, Tone, button},
    page_scroll, quiet_dropdown, text_input, v_flex,
};
use std::{num::NonZeroU16, path::PathBuf};

mod guest;
mod helper;
mod host;
mod mode;
mod nodes;
mod session;
mod world;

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

pub(in crate::panel) struct ManageConnections;
impl axlauncher_ui::EventEmitter<ManageConnections> for RoomsPanel {}

pub(in crate::panel) struct RoomsPanel {
    events: DesktopEvents,
    accounts: Entity<AccountsPanel>,
    visible: bool,
    subscriptions: PanelSubscriptions,
    window: AnyWindowHandle,
    role: Role,
    port: Entity<InputState>,
    manual_port: bool,
    confirmed_port: Option<NonZeroU16>,
    discovery: Option<world::Discovery>,
    helper_choice: Option<axlauncher_ui::Task<()>>,
    login: Option<axlauncher_ui::Task<Option<()>>>,
    code: Entity<InputState>,
    advanced: bool,
    node_search: Entity<InputState>,
    node_scroll: ScrollHandle,
    terra: Option<PathBuf>,
    frpc: Option<PathBuf>,
    provider: Provider,
    candidate: Option<Node>,
    selected: Option<(ConnectionId, u32)>,
    node_request: bool,
    protected: bool,
    ending: bool,
    problem: Option<Failure>,
}
impl RoomsPanel {
    pub(in crate::panel) fn create(
        events: &DesktopEvents,
        accounts: &Entity<AccountsPanel>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| Self {
            events: events.clone(),
            accounts: accounts.clone(),
            visible: false,
            subscriptions: PanelSubscriptions::new(EventScope::System),
            window: window.window_handle(),
            role: Role::Guest,
            manual_port: false,
            confirmed_port: None,
            discovery: None,
            helper_choice: None,
            login: None,
            port: cx.new(|cx| InputState::new(window, cx).placeholder(tr(cx, "rooms.port"))),
            code: cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(true)
                    .placeholder(tr(cx, "rooms.code"))
            }),
            advanced: false,
            node_search: cx
                .new(|cx| InputState::new(window, cx).placeholder(tr(cx, "rooms.search"))),
            node_scroll: ScrollHandle::new(),
            terra: None,
            frpc: None,
            provider: Provider::Terracotta,
            candidate: None,
            selected: None,
            node_request: false,
            protected: true,
            ending: false,
            problem: None,
        })
    }

    fn clear_invite(&self, window: &mut Window, cx: &mut App) {
        self.code.update(cx, |s, cx| s.set_value("", window, cx));
    }

    fn observe_sakura(&mut self, current: Option<ConnectionId>) {
        if self.selected.is_some_and(|(id, _)| Some(id) != current) {
            self.selected = None;
            self.protected = true;
        }
    }
}
impl RoomsPanel {
    fn room_player(&self, cx: &App) -> String {
        self.accounts
            .read(cx)
            .selected()
            .map_or_else(|| "Anonymous".to_owned(), |player| player.name().to_owned())
    }

    fn peer_notice(&self, cx: &App) -> AnyElement {
        div()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(crate::i18n::interpolate(
                tr(cx, "rooms.peer"),
                &[("player", &self.room_player(cx))],
            ))
            .into_any_element()
    }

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
    pub(in crate::panel) fn initialize(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        cx.observe(&self.accounts, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(&self.port, window, Self::port_input)
            .detach();
        cx.subscribe_in(&self.code, window, Self::invite_input)
            .detach();
        cx.subscribe(&self.node_search, Self::node_search_changed)
            .detach();
        self.subscriptions
            .subscribe(&self.events, "room-changed", Self::room_changed, cx);
        let connections = self.accounts.read(cx).connections();
        cx.observe(&connections, |v, panel, cx| {
            v.observe_sakura(panel.read(cx).sakura_id());
            cx.notify();
        })
        .detach();
        if self.accounts.read(cx).desktop().is_some() {
            self.room_request(Request::Recover(rooms::Recovery::Automatic), cx);
        }
    }
    fn room_changed(&mut self, event: &EventView<rooms::Changed>, cx: &mut Context<'_, Self>) {
        let view = rooms::snapshot(&self.events);
        if view.phase == Phase::Failed && event.payload().phase != Phase::Failed {
            return;
        }
        self.observe_room(&view, cx);
        self.watch_world(cx);
        if matches!(view.phase, Phase::Idle | Phase::Failed) {
            self.node_request = false;
        }
        if view.phase == Phase::Idle {
            self.load_missing_nodes(cx);
        }
        self.accounts
            .read(cx)
            .connections()
            .update(cx, |_, cx| cx.notify());
        cx.notify();
    }
    fn room_request(&mut self, request: Request, cx: &mut Context<'_, Self>) {
        self.ending = false;
        let nodes = matches!(request, Request::Nodes | Request::Probe);
        self.problem = rooms::start(&self.events, self.accounts.read(cx).desktop(), request).err();
        if self.problem.is_none() {
            self.node_request = nodes;
        }
        cx.notify();
    }
    pub(in crate::panel) fn set_visible(&mut self, visible: bool, cx: &mut Context<'_, Self>) {
        self.visible = visible;
        self.room_page_changed(cx);
        cx.notify();
    }

    fn menu_action(
        owner: axlauncher_ui::WeakEntity<Self>,
        apply: impl Fn(&mut Self, &mut Window, &mut Context<'_, Self>) + 'static,
    ) -> impl Fn(&mut Window, &mut App) {
        move |window, cx| {
            axlauncher_expected_discard::discard_expected(
                owner.update(cx, |view, cx| apply(view, window, cx)),
                axlauncher_expected_discard::DiscardReason::EntityGone,
            );
        }
    }

    fn rooms_view(
        &self,
        view: &Snapshot,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let layout = PageLayout::new(window, cx);
        let mut drafting = false;
        let content = match view.phase {
            Phase::Preparing | Phase::Stopping if !self.node_request => {
                self.room_progress(view.phase, cx)
            }
            Phase::DownloadingTerracotta
            | Phase::DownloadingSakura
            | Phase::Opening
            | Phase::Retrying(_) => self.room_progress(view.phase, cx),
            Phase::Active | Phase::Degraded => self.room_active(view, cx),
            Phase::Idle | Phase::Failed | Phase::Probing | Phase::Preparing | Phase::Stopping => {
                drafting = true;
                self.room_draft(view, layout, window, cx)
            }
        };
        let tools = h_flex()
            .justify_end()
            .child(self.room_provider(!drafting, cx));
        let heading = layout
            .header(tr(cx, "navigation.rooms"), tools, cx)
            .when(drafting, |col| {
                col.child(h_flex().child(self.room_roles(cx)))
            });
        let body = layout
            .body()
            .gap_3()
            .when(view.cleanup && self.provider == Provider::Sakura, |col| {
                col.child(self.cleanup_notice(view, cx))
            })
            .child(content);
        v_flex()
            .debug_selector(|| "rooms-page".into())
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(heading)
            .child(page_scroll("rooms-scroll", body))
            .when(self.provider == Provider::Terracotta, |page| {
                page.child(Self::terracotta_credit(cx))
            })
            .into_any_element()
    }

    fn room_roles(&self, cx: &Context<'_, Self>) -> QuietTabs {
        QuietTabs::segmented("room-role")
            .tab(None, tr(cx, "rooms.guest"))
            .tab(None, tr(cx, "rooms.host"))
            .selected_index(usize::from(self.role == Role::Host))
            .on_change(cx.listener(|v, ix, w, cx| {
                v.change_role([Role::Guest, Role::Host][*ix], w, cx);
            }))
    }

    fn room_draft(
        &self,
        view: &Snapshot,
        layout: PageLayout,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let wide = layout.content_width() >= axlauncher_ui::px(900.);
        let form = match self.role {
            Role::Host => self.host_form(view, window, cx),
            Role::Guest => self.guest_form(wide, cx),
        };
        v_flex()
            .gap_3()
            .when_some(
                self.problem
                    .filter(|err| *err != Failure::Cleanup || self.provider == Provider::Sakura),
                |col, err| {
                    col.child(
                        h_flex()
                            .debug_selector(|| "room-error".into())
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
                },
            )
            .child(form)
            .into_any_element()
    }

    fn retry_message(attempt: u8, cx: &App) -> String {
        crate::i18n::interpolate(
            tr(cx, "rooms.retrying"),
            &[
                ("attempt", &attempt.to_string()),
                ("total", &rooms::MAX_JOIN_RETRIES.to_string()),
            ],
        )
    }

    fn room_progress(&self, phase: Phase, cx: &Context<'_, Self>) -> AnyElement {
        let message: axlauncher_ui::SharedString = match phase {
            Phase::Preparing if self.node_request => tr(cx, "rooms.loading-nodes").into(),
            Phase::DownloadingTerracotta => tr(cx, "rooms.downloading-terra").into(),
            Phase::DownloadingSakura => tr(cx, "rooms.downloading-frpc").into(),
            Phase::Opening => tr(cx, "rooms.opening").into(),
            Phase::Retrying(attempt) => Self::retry_message(attempt, cx).into(),
            Phase::Stopping => tr(cx, "rooms.stopping").into(),
            _ => tr(cx, "rooms.preparing").into(),
        };
        library::preference_row(
            div()
                .id("room-progress")
                .debug_selector(|| "room-progress".into())
                .role(axlauncher_ui::Role::Status)
                .aria_label(message.clone())
                .child(message),
            Self::room_action("rooms.cancel", false, cx)
                .debug_selector(|| "room-cancel".into())
                .disabled(phase == Phase::Stopping)
                .on_click(cx.listener(|v, _, window, cx| v.cancel_room_request(window, cx))),
            cx,
        )
        .into_any_element()
    }
    fn cancel_room_request(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.role == Role::Guest {
            self.clear_invite(window, cx);
        }
        if self.node_request {
            self.advanced = false;
        }
        rooms::stop(&self.events);
        cx.notify();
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
    fn room_page_changed(&mut self, cx: &mut Context<'_, Self>) {
        self.watch_world(cx);
        self.load_missing_nodes(cx);
    }
}

impl axlauncher_ui::Render for RoomsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.rooms_view(&rooms::snapshot(&self.events), window, cx)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/shell/rooms.rs"]
mod tests;
