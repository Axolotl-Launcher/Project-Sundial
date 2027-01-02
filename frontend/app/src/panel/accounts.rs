// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::Arc;

pub(crate) use axlauncher_core::desktop::accounts::DesktopAccounts;
#[cfg(feature = "dev-tools")]
use axlauncher_core::desktop::accounts::PreviewSession;
use axlauncher_core::desktop::accounts::{
    Account, AccountRootSession, AccountSnapshot, AccountSnapshotSlot, Change,
    LaunchAccountSettled, SignInCommit, SignInProxy, for_root,
};
use axlauncher_core::desktop::bootstrap::DataRoot;
use axlauncher_core::desktop::events::DesktopEvents;
use axlauncher_core::desktop::settings::SettingsSnapshot;
use axlauncher_core::desktop::{launching::Player, settings::fallen_proxy};
use axlauncher_ui::prelude::*;
use axlauncher_ui::{
    AsyncApp, AsyncWindowContext, Context, Entity, FocusHandle, InputEvent, InputState, Task,
    WeakEntity, Window,
};

mod capsule;
mod dialog;
mod login;
mod players;
mod render;
mod studio;
mod switcher;
pub(super) use capsule::OpenAccountCenter;
pub(super) use dialog::show_dialog;
pub(super) use switcher::{AccountPlacement, account_block, account_capsule};
mod third_party;
mod view_state;
use view_state::accept_account_snapshot;

type AccountResult = Result<(AccountSnapshot, Option<String>), String>;
type FormInput<Owner> =
    fn(&mut Owner, &Entity<InputState>, &InputEvent, &mut Window, &mut Context<'_, Owner>);

#[derive(Default)]
struct SignInCancellation(SignInCommit);

impl Drop for SignInCancellation {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

pub(super) struct AccountsPanel {
    connections: Entity<super::connections::Connections>,
    appearance: studio::Appearance,
    service: Option<Arc<DesktopAccounts>>,
    events: DesktopEvents,
    root_session: AccountRootSession,
    pending_snapshot: Option<AccountSnapshotSlot>,
    proxy: Option<SignInProxy>,
    snapshot: Option<AccountSnapshot>,
    error: Option<String>,
    working: bool,
    adding: bool,
    add_offline: bool,
    custom_uuid: bool,
    portraits: studio::Portraits,
    name: Entity<InputState>,
    uuid: Entity<InputState>,
    offline_scope: FocusHandle,
    offline_trigger: FocusHandle,
    login: Option<login::Attempt>,
    third_party: third_party::Form,
}

impl AccountsPanel {
    pub(super) fn new(
        paths: Option<&DataRoot>,
        settings: Option<&SettingsSnapshot>,
        events: DesktopEvents,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx));
        let uuid = cx.new(|cx| InputState::new(window, cx));
        for input in [&name, &uuid] {
            cx.subscribe_in(input, window, Self::offline_form_input)
                .detach();
        }
        let third_party = third_party::Form::new(window, cx, Self::third_party_input);
        cx.on_app_quit(|panel, _| {
            panel.pending_snapshot = None;
            std::future::ready(())
        })
        .detach();
        cx.on_release(|panel, cx| {
            panel.appearance.release(cx);
            panel.portraits.clear(cx);
        })
        .detach();
        cx.observe_window_activation(window, Self::focus_changed)
            .detach();
        let service = account_service(paths, &events);
        let error = service.as_ref().err().cloned();
        let mut panel = Self {
            appearance: studio::Appearance::new(cx),
            connections: super::connections::create(
                service.as_ref().ok().cloned(),
                events.clone(),
                window,
                cx,
            ),
            service: service.ok(),
            events,
            root_session: AccountRootSession::default(),
            pending_snapshot: None,
            proxy: fallen_proxy(settings),
            snapshot: None,
            error,
            working: false,
            adding: false,
            add_offline: false,
            custom_uuid: false,
            portraits: studio::Portraits::default(),
            name,
            uuid,
            offline_scope: cx.focus_handle(),
            offline_trigger: cx.focus_handle(),
            login: None,
            third_party,
        };
        panel.refresh_accounts(cx);
        panel
    }

    fn focus_changed(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if window.is_window_active() && !self.is_busy() {
            self.refresh_accounts(cx);
        }
    }
    pub(super) fn reload(&mut self, paths: Option<&DataRoot>, cx: &mut Context<'_, Self>) {
        self.update_paths(paths);
        self.refresh_appearance(cx);
        cx.notify();
    }

    pub(super) fn connections(&self) -> Entity<super::connections::Connections> {
        self.connections.clone()
    }
    pub(super) fn desktop(&self) -> Option<Arc<DesktopAccounts>> {
        self.service.clone()
    }

    pub(super) fn selected(&self) -> Option<&Account> {
        self.snapshot.as_ref()?.selected()
    }

    fn update_paths(&self, paths: Option<&DataRoot>) {
        if let (Some(service), Some(paths)) = (&self.service, paths) {
            service.update_root_paths(paths);
        }
    }

    pub(super) fn configure_sign_in(&mut self, settings: Option<&SettingsSnapshot>) {
        self.proxy = fallen_proxy(settings);
    }

    pub(super) fn player(&self) -> Option<(&str, Player)> {
        launch_player(
            self.snapshot.as_ref()?,
            self.service.as_ref()?,
            self.proxy.clone(),
        )
    }

    fn is_current(&self, current: &Arc<DesktopAccounts>) -> bool {
        self.service
            .as_ref()
            .is_some_and(|service| Arc::ptr_eq(service, current))
    }

    fn controls_disabled(&self) -> bool {
        self.service.is_none() || self.is_busy() || self.add_offline || self.third_party.is_open()
    }

    fn is_busy(&self) -> bool {
        self.working || self.login.is_some() || self.third_party.is_working()
    }

    #[cfg(feature = "dev-tools")]
    pub(super) fn preview_session(&self) -> Option<PreviewSession> {
        Some(
            self.service
                .as_ref()?
                .preview(self.selected()?, self.proxy.clone()),
        )
    }

    fn refresh_accounts(&mut self, cx: &mut Context<'_, Self>) {
        self.change_accounts(AccountAction::Read, cx);
    }

    fn change_accounts(&mut self, action: AccountAction, cx: &mut Context<'_, Self>) {
        self.start_account_action(action, None, cx);
    }

    fn start_account_action(
        &mut self,
        action: AccountAction,
        form_window: Option<&mut Window>,
        cx: &mut Context<'_, Self>,
    ) {
        let Some(service) = self.service.clone() else {
            return;
        };
        if self.is_busy() {
            return;
        }
        let accounts = Arc::clone(&service);
        let Some(task) = self.run_account_task(
            async move {
                accounts
                    .change(action)
                    .await
                    .map_err(|error| error.to_string())
            },
            cx,
        ) else {
            return;
        };
        self.working = true;
        self.error = None;
        let foreground = match form_window {
            Some(window) => cx.spawn_in(window, async move |view, cx| {
                Self::show_form_result(view, cx, service, task).await;
            }),
            None => cx.spawn(async move |view, cx| {
                Self::show_account_action(view, cx, service, task).await;
            }),
        };
        foreground.detach();
        cx.notify();
    }

    fn finish_account_action(
        &mut self,
        service: &Arc<DesktopAccounts>,
        result: AccountResult,
        cx: &mut Context<'_, Self>,
    ) {
        if !self.is_current(service) {
            return;
        }
        self.working = false;
        match result {
            Ok((snapshot, notice)) => self.finish_account_change(Some(snapshot), notice, cx),
            Err(error) => self.finish_account_change(None, Some(error), cx),
        }
        self.skin_edit_finished(cx);
    }

    fn finish_account_change(
        &mut self,
        snapshot: Option<AccountSnapshot>,
        error: Option<String>,
        cx: &mut Context<'_, Self>,
    ) {
        let slot = self.pending_snapshot.take();
        if let Some((service, slot)) = self.service.as_ref().zip(slot) {
            accept_account_snapshot(
                snapshot,
                &mut self.snapshot,
                &mut self.root_session,
                service.root(),
                slot,
            );
            self.appearance_changed(cx);
        }
        self.error = error;
        cx.notify();
    }

    pub(super) fn sync_launch_accounts(
        &mut self,
        event: LaunchAccountSettled,
        cx: &mut Context<'_, Self>,
    ) {
        if self
            .service
            .as_ref()
            .is_some_and(|service| service.session() == event.session())
        {
            self.refresh_accounts(cx);
        }
    }

    pub(super) fn account_selection_pending(&self) -> bool {
        self.working
    }

    async fn show_account_action(
        view: WeakEntity<Self>,
        cx: &mut AsyncApp,
        service: Arc<DesktopAccounts>,
        task: Task<AccountResult>,
    ) {
        let result = task.await;
        axlauncher_expected_discard::discard_expected(
            view.update(cx, |view, cx| {
                view.finish_account_action(&service, result, cx)
            }),
            axlauncher_expected_discard::DiscardReason::EntityGone,
        );
    }

    fn finish_offline_form(
        &mut self,
        service: &Arc<DesktopAccounts>,
        result: AccountResult,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if self.is_current(service) && matches!(result, Ok((_, None))) {
            self.adding = false;
            self.close_offline_form(window, cx);
        }
        self.finish_account_action(service, result, cx);
    }

    async fn show_form_result(
        view: WeakEntity<Self>,
        cx: &mut AsyncWindowContext,
        service: Arc<DesktopAccounts>,
        task: Task<AccountResult>,
    ) {
        let result = task.await;
        axlauncher_expected_discard::discard_expected(
            view.update_in(cx, |view, window, cx| {
                view.finish_offline_form(&service, result, window, cx);
            }),
            axlauncher_expected_discard::DiscardReason::EntityGone,
        );
    }
}

fn launch_player<'a>(
    snapshot: &'a AccountSnapshot,
    service: &Arc<DesktopAccounts>,
    fallen_proxy: Option<SignInProxy>,
) -> Option<(&'a str, Player)> {
    let account = snapshot.selected()?;
    let player = Player::Saved {
        service: Arc::clone(service),
        key: account.key(),
        fallen_proxy,
    };
    Some((account.name(), player))
}

fn account_service(
    paths: Option<&DataRoot>,
    events: &DesktopEvents,
) -> Result<Arc<DesktopAccounts>, String> {
    match paths {
        Some(data) => Ok(for_root(data.clone(), events)),
        None => axlauncher_core::desktop::accounts::for_user(events),
    }
}

use Change as AccountAction;

#[cfg(test)]
#[path = "../../../../tests/frontend/app/src/panel/accounts.rs"]
mod tests;
