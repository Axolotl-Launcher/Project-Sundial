// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use axlauncher_core::desktop::events::DesktopEvents;
use axlauncher_ui::{AsyncApp, BackgroundExecutor, Task, WeakEntity};
use rooms::World;
use std::{num::NonZeroU16, time::Duration};

pub(super) struct Discovery {
    port: Option<NonZeroU16>,
    result: Result<World, Failure>,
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

    pub(super) fn detected_world(&self) -> Option<&World> {
        self.rooms.discovery.as_ref()?.result.as_ref().ok()
    }

    pub(super) fn watch_world(&mut self, cx: &mut Context<'_, Self>) {
        if self.page != Page::Rooms || self.rooms.role != Role::Host {
            self.rooms.discovery = None;
            return;
        }
        let phase = rooms::snapshot(&self.events).phase;
        if !(matches!(phase, Phase::Idle | Phase::Failed | Phase::Probing)
            || phase == Phase::Preparing && self.rooms.loading_nodes)
        {
            self.rooms.discovery = None;
            return;
        }
        let Ok(port) = self.reported_port(cx) else {
            self.rooms.discovery = None;
            cx.notify();
            return;
        };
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
            result: Err(Failure::NoWorld),
            _task: task,
        });
        cx.notify();
    }

    fn world_found(&mut self, result: Result<World, Failure>, cx: &mut Context<'_, Self>) {
        if let Some(discovery) = &mut self.rooms.discovery
            && discovery.result != result
        {
            discovery.result = result;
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
        .when(manual, |group| {
            group.child(
                div().debug_selector(|| "room-port-input".into()).child(
                    text_input(&self.rooms.port, false, cx)
                        .id("room-port")
                        .aria_label(tr(cx, "rooms.port-label"))
                        .w_full(),
                ),
            )
        })
        .child(self.world_status(cx))
        .into_any_element()
    }

    fn world_status(&self, cx: &App) -> AnyElement {
        let failure = match &self.rooms.discovery {
            Some(Discovery {
                result: Ok(world), ..
            }) => {
                return h_flex()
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
                    .into_any_element();
            }
            Some(Discovery {
                result: Err(error), ..
            }) => *error,
            None => self.reported_port(cx).err().unwrap_or(Failure::NoWorld),
        };
        if failure == Failure::Conflict && self.rooms.provider == Provider::Terracotta {
            return Self::room_note("rooms.binding", cx);
        }
        if failure == Failure::NoWorld {
            return Self::room_note("rooms.lan", cx);
        }
        div()
            .debug_selector(|| "room-port-error".into())
            .text_sm()
            .text_color(cx.theme().danger)
            .child(tr(cx, Self::room_error(failure)))
            .into_any_element()
    }

    async fn poll_world(
        events: DesktopEvents,
        port: Option<NonZeroU16>,
        executor: BackgroundExecutor,
        root: WeakEntity<Self>,
        cx: &mut AsyncApp,
    ) {
        if port.is_some() {
            executor.timer(Duration::from_millis(300)).await;
        }
        while {
            let source = events.clone();
            let check = futures::future::lazy(move |_| source.discover_world(port));
            let result = executor.spawn(check).await;
            root.update(cx, |v, cx| v.world_found(result, cx)).is_ok()
        } {
            executor.timer(Duration::from_secs(2)).await;
        }
    }
}
