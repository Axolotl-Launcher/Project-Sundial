// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::events::DesktopEvents;
use axlauncher_ui::{AsyncApp, BackgroundExecutor, Task, WeakEntity};
use rooms::World;
use std::time::Duration;

pub(super) struct Discovery {
    port: Option<NonZeroU16>,
    result: Option<Result<World, Failure>>,
    _task: Task<()>,
}

impl RootView {
    fn reported_port(&self, cx: &App) -> Result<Option<NonZeroU16>, Failure> {
        let input = self.rooms.port.read(cx).value();
        let value = input.trim();
        if !self.rooms.manual_port || value.is_empty() {
            return Ok(None);
        }
        if value.len() > 5 || !value.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Failure::Port);
        }
        value.parse().map(Some).map_err(|_| Failure::Port)
    }

    pub(super) fn port_input(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        _: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match event {
            InputEvent::Change => {
                self.watch_world(cx);
                cx.notify();
            }
            InputEvent::PressEnter {
                secondary: false,
                shift: false,
            } => self.confirm_port(cx),
            _ => {}
        }
    }

    fn confirm_port(&mut self, cx: &mut Context<'_, Self>) {
        let Ok(Some(port)) = self.reported_port(cx) else {
            return;
        };
        if self.page != Page::Rooms || self.rooms.role != Role::Host {
            return;
        }
        self.rooms.confirmed_port = Some(port);
        self.rooms.discovery = None;
        self.watch_world(cx);
        cx.notify();
    }

    pub(super) fn detected_world(&self) -> Option<&World> {
        self.rooms
            .discovery
            .as_ref()?
            .result
            .as_ref()?
            .as_ref()
            .ok()
    }

    pub(super) fn watch_world(&mut self, cx: &mut Context<'_, Self>) {
        if self.page != Page::Rooms || self.rooms.role != Role::Host {
            self.rooms.discovery = None;
            return;
        }
        let phase = rooms::snapshot(&self.events).phase;
        if !matches!(
            phase,
            Phase::Idle | Phase::Failed | Phase::Probing | Phase::Stopping | Phase::Preparing
        ) {
            self.rooms.discovery = None;
            return;
        }
        let port = match self.reported_port(cx) {
            Ok(None) => None,
            Ok(port) if port == self.rooms.confirmed_port => port,
            _ => {
                self.rooms.confirmed_port = None;
                self.rooms.discovery = None;
                return;
            }
        };
        self.rooms.confirmed_port = port;
        if self
            .rooms
            .discovery
            .as_ref()
            .is_some_and(|d| d.port == port)
        {
            return;
        }
        let events = self.events.clone();
        let executor = cx.background_executor().clone();
        let task = cx
            .spawn(async move |root, cx| Self::poll_world(events, port, executor, root, cx).await);
        self.rooms.discovery = Some(Discovery {
            port,
            result: None,
            _task: task,
        });
        cx.notify();
    }

    fn world_found(
        &mut self,
        port: Option<NonZeroU16>,
        result: Result<World, Failure>,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(discovery) = &mut self.rooms.discovery
            && discovery.port == port
            && discovery.result.as_ref() != Some(&result)
        {
            discovery.result = Some(result);
            cx.notify();
        }
    }

    pub(super) fn world_group(&self, cx: &Context<'_, Self>) -> AnyElement {
        let manual = self.rooms.manual_port;
        let key = if manual {
            "rooms.detect"
        } else {
            "rooms.manual-port"
        };
        let toggle = button("room-manual-port", Tone::Plain, cx)
            .debug_selector(|| "room-manual-port".into())
            .label(tr(cx, key))
            .on_click(cx.listener(move |v, _, _, cx| {
                v.rooms.manual_port = !manual;
                v.rooms.confirmed_port = None;
                v.watch_world(cx);
                cx.notify();
            }));
        library::settings_group_with_actions(
            tr(cx, "rooms.world"),
            DesignIcon::Globe,
            Some(toggle),
            cx,
        )
        .debug_selector(|| "room-world-panel".into())
        .when(manual, |group| group.child(self.manual_input(cx)))
        .children(self.world_status(cx))
        .into_any_element()
    }

    fn manual_input(&self, cx: &Context<'_, Self>) -> AnyElement {
        let input = text_input(&self.rooms.port, false, cx)
            .id("room-port")
            .aria_label(tr(cx, "rooms.port-label"))
            .w_full();
        let confirm = Self::room_action("rooms.confirm-port", false, cx)
            .debug_selector(|| "room-confirm-port".into())
            .disabled(!matches!(self.reported_port(cx), Ok(Some(_))))
            .on_click(cx.listener(|v, _, _, cx| v.confirm_port(cx)));
        h_flex()
            .gap_2()
            .child(
                div()
                    .debug_selector(|| "room-port-input".into())
                    .flex_1()
                    .min_w_0()
                    .child(input),
            )
            .child(confirm)
            .into_any_element()
    }

    fn world_status(&self, cx: &App) -> Option<AnyElement> {
        let failure = match self
            .rooms
            .discovery
            .as_ref()
            .and_then(|d| d.result.as_ref())
        {
            Some(Ok(world)) => {
                return Some(
                    h_flex()
                        .debug_selector(|| "room-world-found".into())
                        .gap_2()
                        .child(
                            Icon::new(DesignIcon::Activity)
                                .size_4()
                                .text_color(cx.theme().success),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(world.status.version.clone()),
                        )
                        .child(format!("{} {}", tr(cx, "rooms.port-label"), world.port()))
                        .into_any_element(),
                );
            }
            Some(Err(error)) => *error,
            None if self.rooms.discovery.is_some() => {
                return Some(Self::room_note("rooms.finding-world", cx));
            }
            None => self.reported_port(cx).err()?,
        };
        if failure == Failure::Conflict && self.rooms.provider == Provider::Terracotta {
            return Some(Self::room_note("rooms.binding", cx));
        }
        let key = match failure {
            Failure::NoWorld | Failure::Ownership if self.rooms.confirmed_port.is_some() => {
                "rooms.port-missing"
            }
            Failure::NoWorld => return Some(Self::room_note("rooms.lan", cx)),
            _ => Self::room_error(failure),
        };
        Some(
            div()
                .debug_selector(|| "room-port-error".into())
                .text_sm()
                .text_color(cx.theme().danger)
                .child(tr(cx, key))
                .into_any_element(),
        )
    }

    async fn poll_world(
        events: DesktopEvents,
        port: Option<NonZeroU16>,
        executor: BackgroundExecutor,
        root: WeakEntity<Self>,
        cx: &mut AsyncApp,
    ) {
        let mut previous = None;
        while {
            let source = events.clone();
            let check =
                futures::future::lazy(move |_| source.discover_world(port, previous.as_ref()));
            let result = executor.spawn(check).await;
            previous = result.as_ref().ok().filter(|_| port.is_none()).cloned();
            root.update(cx, |v, cx| v.world_found(port, result, cx))
                .is_ok()
        } {
            executor.timer(Duration::from_secs(2)).await;
        }
    }
}
