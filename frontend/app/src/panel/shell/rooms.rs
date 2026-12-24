// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Local draft for the room controlled by the desktop session.
use super::{Page, RootView};
use crate::event_subscriptions::PanelSubscriptions;
use crate::i18n::tr;
use axlauncher_core::desktop::events::{EventScope, EventView};
use axlauncher_core::desktop::rooms::{self, Failure, Invite, Node, Phase, Request, Snapshot};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, AnyElement, App, Button, Context, DesignIcon, Disableable, Entity, Input,
    InputState, IntoElement, Window, div, h_flex,
    library::{self, Tone, button},
    v_flex,
};
use std::path::PathBuf;

mod guest;
mod host;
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

pub(in crate::panel) struct Form {
    subscriptions: PanelSubscriptions,
    role: Role,
    provider: Provider,
    port: Entity<InputState>,
    code: Entity<InputState>,
    password: Entity<InputState>,
    invite: Option<Invite>,
    manual: bool,
    terra: Option<PathBuf>,
    frpc: Option<PathBuf>,
    candidate: Option<Node>,
    selected: Option<u32>,
    protected: bool,
    returning: bool,
    ending: bool,
    problem: Option<Failure>,
}
impl Form {
    pub(in crate::panel) fn new(window: &mut Window, cx: &mut App) -> Self {
        Self {
            subscriptions: PanelSubscriptions::new(EventScope::System),
            role: Role::Host,
            provider: Provider::Terracotta,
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
            candidate: None,
            selected: None,
            protected: true,
            returning: false,
            ending: false,
            problem: None,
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
        Input::new(state)
            .id(key)
            .aria_label(tr(cx, key))
            .w_full()
            .into_any_element()
    }
    pub(in crate::panel) fn bind_rooms(&mut self, cx: &mut Context<'_, Self>) {
        self.rooms
            .subscriptions
            .subscribe(&self.events, "room-changed", Self::room_changed, cx);
        if self.accounts.read(cx).desktop().is_some() {
            self.room_request(Request::Recover(rooms::Recovery::Automatic), cx);
        }
    }
    fn room_changed(&mut self, _: &EventView<rooms::Changed>, cx: &mut Context<'_, Self>) {
        self.rooms.observe_room(&rooms::snapshot(&self.events));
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
            }));
        v_flex()
            .gap_3()
            .child(self.accounts.read(cx).connections())
            .when(self.rooms.returning, |col| col.child(h_flex().child(back)))
            .into_any_element()
    }
    pub(in crate::panel) fn rooms_page(&self, cx: &Context<'_, Self>) -> AnyElement {
        let view = rooms::snapshot(&self.events);
        let body = match view.phase {
            Phase::Preparing | Phase::Opening | Phase::Stopping => {
                self.room_progress(view.phase, cx)
            }
            Phase::Active | Phase::Degraded => self.room_active(&view, cx),
            Phase::Idle | Phase::Failed => self.room_draft(&view, cx),
        };
        v_flex()
            .debug_selector(|| "rooms-page".into())
            .w_full()
            .min_w_0()
            .gap_3()
            .when(view.cleanup, |page| {
                page.child(self.cleanup_notice(&view, cx))
            })
            .child(body)
            .into_any_element()
    }
    fn room_draft(&self, view: &Snapshot, cx: &Context<'_, Self>) -> AnyElement {
        let tabs = [(Role::Host, "rooms.host"), (Role::Guest, "rooms.guest")].map(|(role, key)| {
            Self::room_action(key, role == self.rooms.role, cx)
                .on_click(cx.listener(move |v, _, w, cx| v.change_role(role, w, cx)))
        });
        let form = match self.rooms.role {
            Role::Host => self.host_form(view, cx),
            Role::Guest => self.guest_form(view, cx),
        };
        v_flex()
            .gap_4()
            .child(h_flex().gap_2().children(tabs))
            .when_some(self.rooms.problem.or(view.failure), |col, err| {
                col.child(
                    div()
                        .text_color(cx.theme().danger)
                        .child(tr(cx, Self::room_error(err))),
                )
            })
            .child(form)
            .into_any_element()
    }
    fn room_progress(&self, phase: Phase, cx: &Context<'_, Self>) -> AnyElement {
        let key = match phase {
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
        let name = instance.map_or(tr(cx, "rooms.select"), |i| i.name());
        let version = instance
            .and_then(|i| i.game())
            .and_then(|game| game.base().or_else(|| game.version()))
            .unwrap_or("—");
        let player = self
            .accounts
            .read(cx)
            .selected()
            .map_or(tr(cx, "rooms.no-player"), |a| a.name());
        let choose = Self::room_action("rooms.select", false, cx)
            .on_click(cx.listener(|v, _, w, cx| v.select_page(Page::Instances, w, cx)));
        library::preference_row(
            v_flex().min_w_0().gap_1().child(name.to_owned()).child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("{version} · {player}")),
            ),
            choose,
            cx,
        )
        .into_any_element()
    }
    fn room_file(&self, provider: Provider, cx: &Context<'_, Self>) -> AnyElement {
        if !cfg!(all(windows, target_arch = "x86_64")) {
            return Self::room_note("rooms.platform", cx);
        }
        let (key, path, url) = match provider {
            Provider::Terracotta => (
                "rooms.terra-file",
                &self.rooms.terra,
                "https://github.com/burningtnt/Terracotta/releases/tag/v0.4.2",
            ),
            Provider::Sakura => (
                "rooms.frpc-file",
                &self.rooms.frpc,
                "https://www.natfrp.com/user/download",
            ),
        };
        let label = if path.is_some() {
            "rooms.replace"
        } else {
            "rooms.pick"
        };
        let pick = Self::room_action(label, false, cx)
            .on_click(cx.listener(move |_, _, _, cx| Self::pick_helper(provider, cx)));
        let link = Self::room_action("rooms.download", false, cx)
            .on_click(move |_, _, cx| cx.open_url(url));
        h_flex()
            .flex_wrap()
            .gap_2()
            .child(div().flex_1().child(tr(cx, key)))
            .child(link)
            .child(pick)
            .into_any_element()
    }
    fn change_role(&mut self, role: Role, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.rooms.role == role {
            return;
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
        cx.notify();
    }
    fn pick_helper(provider: Provider, cx: &mut Context<'_, Self>) {
        let pick = axlauncher_ui::choose_file(tr(cx, "rooms.pick"), cx);
        cx.spawn(async move |view, cx| {
            let result = pick.await;
            view.update(cx, |v, cx| v.accept_helper(provider, result, cx))
                .ok();
        })
        .detach();
    }
    fn accept_helper(
        &mut self,
        provider: Provider,
        result: Result<Option<PathBuf>, String>,
        cx: &mut Context<'_, Self>,
    ) {
        cx.notify();
        match result {
            Ok(Some(path)) if provider == Provider::Terracotta => self.rooms.terra = Some(path),
            Ok(Some(path)) => self.rooms.frpc = Some(path),
            Ok(None) => return,
            Err(_) => {
                self.rooms.problem = Some(Failure::Helper);
                return;
            }
        }
        self.rooms.problem = None;
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/panel/shell/rooms.rs"]
mod tests;
