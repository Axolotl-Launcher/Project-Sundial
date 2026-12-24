// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! User-scoped service connections in Launcher settings.
use crate::event_subscriptions::start_account_request;
use crate::i18n::tr;
use axlauncher_core::desktop::accounts::{
    DesktopAccounts, SignInCommit,
    external::{AttemptId, Command, Connection, ConnectionId, Failure, Outcome, Provider, Status},
};
use axlauncher_core::desktop::events::DesktopEvents;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, Context, DesignIcon, Disableable, Entity, FocusHandle,
    Focusable, Icon, Input, InputEvent, InputState, IntoElement, Label, QuietMenuItem, Render,
    Window, WindowExt, div, h_flex,
    library::{self, Tone, button},
    open_quiet_dialog, px, quiet_dropdown, v_flex,
};
use std::sync::Arc;

mod dialog;
pub(super) use dialog::create;

const PANEL: &str = "https://www.natfrp.com/user/profile";

pub(super) struct Connections {
    service: Option<Arc<DesktopAccounts>>,
    rows: [Connection; 2],
    events: DesktopEvents,
    message: Option<&'static str>,
    pending: Option<Pending>,
    input: Entity<InputState>,
    trigger: FocusHandle,
    step: Option<Step>,
}

struct Pending {
    cancel: SignInCommit,
    progress: &'static str,
    dismissed: bool,
    _task: axlauncher_ui::Task<()>,
}

#[derive(Clone, PartialEq)]
enum Step {
    Key(AttemptId),
    Review {
        attempt: AttemptId,
        name: String,
        replacing: bool,
        restricted: bool,
    },
    Temporary(AttemptId),
    Disconnect(ConnectionId),
}

impl Connections {
    fn new(
        service: Option<Arc<DesktopAccounts>>,
        events: DesktopEvents,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).masked(true));
        cx.subscribe_in(&input, window, Self::key_event).detach();
        cx.observe_window_activation(window, Self::activation)
            .detach();
        let mut panel = Self {
            service,
            rows: [
                Connection::empty(Provider::SakuraFrp),
                Connection::empty(Provider::Shimu),
            ],
            events,
            message: None,
            pending: None,
            input,
            trigger: cx.focus_handle(),
            step: None,
        };
        panel.request(Command::List, window, cx);
        panel
    }

    fn activation(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if window.is_window_active() && self.step.is_none() {
            self.request(Command::List, window, cx)
        }
    }

    fn key_event(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if matches!(
            event,
            InputEvent::PressEnter {
                secondary: false,
                shift: false
            }
        ) && matches!(self.step, Some(Step::Key(_)))
        {
            self.submit(&self.step.clone(), window, cx);
        }
    }

    fn request(&mut self, command: Command, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.pending.is_some() {
            return;
        }
        let Some(service) = self.service.clone() else {
            self.message = Some("connections.storage");
            return;
        };
        let progress = match command {
            Command::Check(_) | Command::Submit(..) => "connections.checking",
            Command::Begin(_) | Command::List => "accounts.status.loading",
            _ => "connections.saving",
        };
        if !matches!(command, Command::List) || self.message == Some("connections.storage") {
            self.message = None;
        }
        let cancel = SignInCommit::default();
        let request = external(service, command, cancel.clone());
        let task = match start_account_request(&self.events, request, cx) {
            Ok(task) => task,
            Err(error) => {
                tracing::warn!(%error, "Could not start a connection request");
                self.message = Some("connections.storage");
                cx.notify();
                return;
            }
        };
        let task = cx.spawn_in(window, async move |view, cx| {
            let result = task.await.unwrap_or(Outcome::Failed(Failure::Storage));
            view.update_in(cx, |view, window, cx| view.finish(result, window, cx))
                .ok();
        });
        self.pending = Some(Pending {
            cancel,
            progress,
            dismissed: false,
            _task: task,
        });
        cx.notify();
    }

    fn finish(&mut self, result: Outcome, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.pending.take().is_some_and(|p| p.dismissed) {
            cx.notify();
            return;
        }
        match result {
            Outcome::Connections(rows) => self.rows = rows,
            Outcome::Key(id) => self.dialog(Step::Key(id), cx),
            Outcome::Review {
                attempt,
                name,
                replacing,
                restricted,
            } => {
                self.step = Some(Step::Review {
                    attempt,
                    name,
                    replacing,
                    restricted,
                })
            }
            Outcome::OfferTemporary(id) => self.step = Some(Step::Temporary(id)),
            Outcome::Finished { cleanup_pending } => {
                self.complete(window, cx);
                self.message = cleanup_pending.then_some("connections.cleanup");
                self.request(Command::List, window, cx);
            }
            Outcome::Failed(failure) => {
                self.message = Some(match failure {
                    Failure::InvalidKey => "connections.invalid",
                    Failure::Unavailable => "connections.unavailable",
                    Failure::Changed => "connections.changed",
                    Failure::Credential => "connections.credential",
                    Failure::Unregistered => "connections.unregistered",
                    Failure::Storage => "connections.storage",
                });
                self.reconcile_failure(failure, window, cx);
            }
            Outcome::Cancelled => {}
        }
        cx.notify();
    }

    fn complete(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.step.take().is_some() {
            window.close_dialog(cx);
            self.trigger.focus(window, cx);
        }
    }

    fn reconcile_failure(
        &mut self,
        failure: Failure,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if failure == Failure::Changed {
            self.complete(window, cx);
            self.request(Command::List, window, cx);
        }
    }

    fn dialog(&mut self, step: Step, cx: &mut Context<'_, Self>) {
        self.step = Some(step);
        self.message = None;
        cx.emit(dialog::Show);
        cx.notify();
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.clear(window, cx);
        let Some(step) = self.step.take() else { return };
        if let Some(pending) = &mut self.pending {
            pending.cancel.cancel();
            pending.dismissed = !pending.cancel.is_saving();
        }
        if let Some(service) = self.service.clone()
            && let Step::Key(id) | Step::Review { attempt: id, .. } | Step::Temporary(id) = step
        {
            let request = external(service, Command::Cancel(id), SignInCommit::default());
            match start_account_request(&self.events, request, cx) {
                Ok(task) => cx.spawn(async move |_, _| discard(task).await).detach(),
                Err(error) => tracing::debug!(%error, "Could not start account prompt dismissal"),
            }
        }
        self.message = None;
        self.trigger.focus(window, cx);
        cx.notify();
    }

    fn clear(&self, window: &mut Window, cx: &mut App) {
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
    }

    fn submit(
        &mut self,
        displayed: &Option<Step>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.pending.is_some() || &self.step != displayed {
            return;
        }
        let command = match self.step {
            Some(Step::Key(id)) => {
                let secret = self.input.read(cx).value().to_string();
                self.clear(window, cx);
                Command::Submit(id, secret)
            }
            Some(Step::Review { attempt, .. }) => Command::Confirm(attempt),
            Some(Step::Temporary(id)) => Command::Temporary(id),
            Some(Step::Disconnect(id)) => Command::Disconnect(id),
            None => return,
        };
        self.request(command, window, cx);
    }

    fn actions(&self, id: ConnectionId, cx: &Context<'_, Self>) -> AnyElement {
        let view = cx.weak_entity();
        let trigger = button("connection-actions", Tone::Normal, cx)
            .label(tr(cx, "connections.manage"))
            .icon(DesignIcon::ChevronDown)
            .track_focus(&self.trigger);
        quiet_dropdown(
            trigger,
            Anchor::TopRight,
            self.pending.is_some(),
            move |menu, _, cx| Self::menu(menu, &view, id, cx),
        )
    }
    fn choose(
        &mut self,
        key: &'static str,
        id: ConnectionId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        match key {
            "connections.check" => self.request(Command::Check(id), window, cx),
            "connections.reconnect" => {
                self.request(Command::Begin(Provider::SakuraFrp), window, cx)
            }
            "connections.website" => cx.open_url(PANEL),
            _ => self.dialog(Step::Disconnect(id), cx),
        }
    }
    fn sign_in(&self, name: &'static str, sakura: bool, cx: &Context<'_, Self>) -> AnyElement {
        button(name, Tone::Normal, cx)
            .label(tr(cx, "connections.login"))
            .when(sakura, |b| b.track_focus(&self.trigger))
            .disabled(!sakura || self.pending.is_some() || self.service.is_none())
            .on_click(cx.listener(|view, _, window, cx| {
                view.request(Command::Begin(Provider::SakuraFrp), window, cx)
            }))
            .into_any_element()
    }
    fn row(&self, connection: &Connection, cx: &Context<'_, Self>) -> AnyElement {
        let sakura = connection.provider == Provider::SakuraFrp;
        let (name, purpose, icon) = if sakura {
            ("connections.sakura", "connections.host", DesignIcon::Globe)
        } else {
            ("connections.shimu", "connections.files", DesignIcon::Boxes)
        };
        let status = match connection.status {
            Status::Disconnected => "connections.off",
            Status::Connected => "connections.on",
            Status::Restricted => "connections.restricted",
            Status::Expired => "connections.expired",
            Status::CredentialUnavailable => "connections.credential",
            Status::Unregistered => "connections.unregistered",
        };
        let progress = self.pending.as_ref().filter(|_| sakura).map(|p| p.progress);
        let label = v_flex()
            .min_w_0()
            .gap_1()
            .child(
                h_flex()
                    .gap_2()
                    .child(Icon::new(icon).size(px(16.)))
                    .child(div().flex_1().min_w_0().child(tr(cx, name))),
            )
            .child(
                div().text_color(cx.theme().muted_foreground).child(
                    connection
                        .name
                        .clone()
                        .unwrap_or_else(|| tr(cx, purpose).into()),
                ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(cx, progress.unwrap_or(status))),
            )
            .when(connection.temporary, |label| {
                label.child(tr(cx, "connections.lifetime"))
            })
            .when_some(
                self.message.filter(|_| sakura && self.step.is_none()),
                |label, key| label.child(div().text_color(cx.theme().danger).child(tr(cx, key))),
            );
        let control = if let Some(id) = connection.id {
            self.actions(id, cx)
        } else {
            self.sign_in(name, sakura, cx)
        };
        library::preference_row(label, div().flex_shrink_0().child(control), cx)
            .debug_selector(move || name.into())
            .into_any_element()
    }
}

impl Render for Connections {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        library::settings_group(tr(cx, "connections.services"), DesignIcon::UserRound, cx)
            .pb_2()
            .children(self.rows.iter().map(|row| self.row(row, cx)))
    }
}

async fn discard(task: axlauncher_ui::Task<Result<Outcome, String>>) {
    if !matches!(task.await, Ok(Outcome::Cancelled)) {
        tracing::debug!("Could not dismiss the pending account prompt");
    }
}

async fn external(
    service: Arc<DesktopAccounts>,
    command: Command,
    cancel: SignInCommit,
) -> Result<Outcome, String> {
    service
        .external(command, &cancel)
        .await
        .map_err(|error| error.to_string())
}
#[cfg(test)]
#[path = "../../../../tests/frontend/app/src/panel/connections.rs"]
mod tests;
