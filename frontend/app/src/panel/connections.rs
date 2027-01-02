// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::event_subscriptions::start_account_request;
use crate::i18n::tr;
use axlauncher_core::desktop::accounts::{
    DesktopAccounts, SignInCommit,
    external::{
        AttemptId, Authorization, Command, Connection, ConnectionId, Failure, Outcome, Provider,
        Status,
    },
};
use axlauncher_core::desktop::events::DesktopEvents;
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    ActiveTheme, Anchor, AnyElement, App, Context, DesignIcon, Disableable, Entity, FocusHandle,
    Focusable, Icon, InputEvent, InputState, IntoElement, Label, QuietMenuItem, Render, Window,
    WindowExt, div, h_flex,
    library::{self, Tone, button},
    open_quiet_dialog, px, quiet_dropdown, text_input, v_flex,
};
use futures::channel::oneshot;
use std::sync::Arc;

mod dialog;
mod rows;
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
    shimu_trigger: FocusHandle,
    callback_trigger: FocusHandle,
    active: Provider,
    step: Option<Step>,
    room_login: Option<oneshot::Sender<ConnectionId>>,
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
    Browser {
        auth: Authorization,
        expanded: bool,
    },
    Review {
        attempt: AttemptId,
        name: String,
        replacing: bool,
        restricted: bool,
    },
    Temporary(AttemptId),
    Disconnect(ConnectionId),
}

impl Step {
    fn attempt(self) -> Option<AttemptId> {
        match self {
            Self::Key(id) | Self::Temporary(id) | Self::Review { attempt: id, .. } => Some(id),
            Self::Browser { auth, .. } => Some(auth.attempt),
            Self::Disconnect(_) => None,
        }
    }
}

impl Connections {
    fn focus_for(&self, provider: Provider) -> &FocusHandle {
        match provider {
            Provider::SakuraFrp => &self.trigger,
            Provider::Shimu => &self.shimu_trigger,
        }
    }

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
            trigger: cx.focus_handle().tab_stop(true),
            shimu_trigger: cx.focus_handle(),
            callback_trigger: cx.focus_handle(),
            active: Provider::SakuraFrp,
            step: None,
            room_login: None,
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
        ) && matches!(self.step, Some(Step::Key(_) | Step::Browser { .. }))
        {
            self.submit(&self.step.clone(), window, cx);
        }
    }

    fn request(&mut self, command: Command, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.pending.is_some() {
            return;
        }
        if let Some(provider) = command.provider() {
            self.active = provider;
        }
        let Some(service) = self.service.clone() else {
            self.message = Some("connections.storage");
            return;
        };
        let progress = match command {
            Command::Wait(_) => "connections.waiting",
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
            axlauncher_expected_discard::discard_expected(
                view.update_in(cx, |view, window, cx| view.finish(result, window, cx)),
                axlauncher_expected_discard::DiscardReason::EntityGone,
            );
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
            Outcome::Connections(rows) => self.show_connections(rows),
            Outcome::Key(id) => self.dialog(Step::Key(id), cx),
            Outcome::Browser(auth) => {
                let id = auth.attempt;
                cx.open_url(auth.url());
                self.dialog(
                    Step::Browser {
                        auth,
                        expanded: false,
                    },
                    cx,
                );
                self.request(Command::Wait(id), window, cx);
            }
            Outcome::Review {
                attempt,
                name,
                replacing,
                restricted,
            } => {
                self.clear(window, cx);
                self.message = None;
                self.step = Some(Step::Review {
                    attempt,
                    name,
                    replacing,
                    restricted,
                })
            }
            Outcome::OfferTemporary(id) => self.step = Some(Step::Temporary(id)),
            Outcome::Finished { cleanup_pending } => {
                self.refresh_after_change(cleanup_pending, window, cx);
            }
            Outcome::Failed(failure) => {
                self.message = Some(match failure {
                    Failure::InvalidKey if self.active == Provider::Shimu => "connections.expired",
                    Failure::InvalidKey => "connections.invalid",
                    Failure::Unavailable => "connections.unavailable",
                    Failure::Changed => "connections.changed",
                    Failure::Credential => "connections.credential",
                    Failure::Denied => "connections.denied",
                    Failure::TimedOut => "connections.timeout",
                    Failure::Hosting => "rooms.busy",
                    Failure::Cleanup => "rooms.cleanup",
                    Failure::Storage => "connections.storage",
                });
                self.reconcile_failure(failure, window, cx);
            }
            Outcome::Cancelled => self.room_login = None,
        }
        cx.notify();
    }

    fn show_connections(&mut self, rows: [Connection; 2]) {
        self.rows = rows;
        if let (Some(reply), Some(id)) = (self.room_login.take(), self.sakura_id())
            && reply.send(id).is_err()
        {
            tracing::debug!("Room closed before SakuraFrp sign-in finished");
        }
    }

    fn refresh_after_change(
        &mut self,
        cleanup_pending: bool,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.step.is_some() {
            self.clear_active_row();
        }
        if self.active == Provider::SakuraFrp
            && let Some(service) = &self.service
        {
            axlauncher_core::desktop::rooms::retry_cleanup(service);
        }
        self.complete(window, cx);
        self.message = cleanup_pending.then_some("connections.cleanup");
        self.request(Command::List, window, cx);
        if self.pending.is_none() {
            self.room_login = None;
        }
    }

    fn complete(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.step.take().is_some() {
            window.close_dialog(cx);
            self.focus_for(self.active).focus(window, cx);
        }
    }

    fn reconcile_failure(
        &mut self,
        failure: Failure,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if failure == Failure::Changed {
            self.clear_active_row();
        }
        if failure == Failure::Changed || matches!(self.step, Some(Step::Browser { .. })) {
            self.clear(window, cx);
            self.room_login = None;
            self.complete(window, cx);
            self.request(Command::List, window, cx);
        } else if self.step.is_none() {
            self.room_login = None;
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
        self.room_login = None;
        if let Some(pending) = &mut self.pending {
            pending.cancel.cancel();
            pending.dismissed = !pending.cancel.is_saving();
        }
        if let Some(service) = self.service.clone()
            && let Some(id) = step.attempt()
        {
            let request = external(service, Command::Cancel(id), SignInCommit::default());
            match start_account_request(&self.events, request, cx) {
                Ok(task) => cx.spawn(async move |_, _| discard(task).await).detach(),
                Err(error) => tracing::debug!(%error, "Could not start account prompt dismissal"),
            }
        }
        self.message = None;
        self.focus_for(self.active).focus(window, cx);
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
        if &self.step != displayed {
            return;
        }
        if let Some(Step::Browser {
            auth,
            expanded: true,
        }) = &self.step
        {
            let link = self.input.read(cx).value();
            self.message = (!auth.submit(&link)).then_some("connections.invalid-link");
            self.clear(window, cx);
            cx.notify();
            return;
        }
        if self.pending.is_some() {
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
            Some(Step::Browser { .. }) | None => return,
        };
        self.request(command, window, cx);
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
