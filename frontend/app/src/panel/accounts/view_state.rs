// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Applies account snapshots after the request's terminal event.

use axlauncher_core::desktop::accounts::{
    AccountRequestSettled, AccountSessionApplied, LaunchAccountSettled,
};
use axlauncher_core::desktop::events::{EventScope, EventView, ReserveError, RootScope};
use axlauncher_ui::{Context, Task};

use super::{AccountRootSession, AccountSnapshot, AccountSnapshotSlot, AccountsPanel};
use crate::event_subscriptions::subscribe_event;
use crate::panel::RootView;

impl AccountsPanel {
    pub(super) fn run_account_task<T: Send + 'static>(
        &mut self,
        request: impl Future<Output = Result<T, String>> + Send + 'static,
        cx: &mut Context<'_, Self>,
    ) -> Option<Task<Result<T, String>>> {
        let slot = self.check_admission(AccountRootSession::reserve_snapshot(&self.events), cx)?;
        let operation = self.check_admission(AccountRequestSettled::reserve(&self.events), cx)?;
        self.pending_snapshot = Some(slot);
        let (registration, mut settled) = subscribe_event::<AccountRequestSettled>(
            &self.events,
            operation.id(),
            "account-request-settled",
        );
        let task = operation.start(self.events.runtime(), request);
        Some(cx.spawn(async move |_, _| {
            let _registration = registration;
            let result = task.await?;
            settled
                .recv()
                .await
                .ok_or_else(|| "Account event delivery interrupted.".to_owned())?;
            result
        }))
    }

    fn check_admission<T>(
        &mut self,
        result: Result<T, ReserveError>,
        cx: &mut Context<'_, Self>,
    ) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(error) => {
                self.error = Some(error.to_string());
                cx.notify();
                None
            }
        }
    }
}

pub(super) fn accept_account_snapshot(
    next: Option<AccountSnapshot>,
    snapshot: &mut Option<AccountSnapshot>,
    session: &mut AccountRootSession,
    root: RootScope,
    slot: AccountSnapshotSlot,
) {
    let Some(next) = next else { return };
    let revision = next.revision();
    if snapshot
        .as_ref()
        .is_some_and(|old| old.revision() > revision)
    {
        return;
    }
    let changed = snapshot.as_ref() != Some(&next);
    *snapshot = Some(next);
    slot.applied(session, root, revision, changed);
}

impl RootView {
    pub(in crate::panel) fn bind_account_events(&mut self, cx: &mut Context<'_, Self>) {
        self.account_events.reset();
        self.account_events.rebind(EventScope::System);
        let events = self.events.clone();
        self.account_events
            .subscribe(&events, "account-view-applied", Self::account_applied, cx);
        self.account_events.subscribe(
            &events,
            "launch-account-settled",
            Self::launch_account_settled,
            cx,
        );
    }

    fn account_applied(
        &mut self,
        event: &EventView<AccountSessionApplied>,
        cx: &mut Context<'_, Self>,
    ) {
        let (AccountSessionApplied::Initialized { root, .. }
        | AccountSessionApplied::Snapshot { root, .. }) = *event.payload();
        if self
            .accounts
            .read(cx)
            .desktop()
            .is_some_and(|service| service.root() == root)
        {
            #[cfg(feature = "dev-tools")]
            self.invalidate_inspection();
            cx.notify();
        }
    }

    fn launch_account_settled(
        &mut self,
        event: &EventView<LaunchAccountSettled>,
        cx: &mut Context<'_, Self>,
    ) {
        self.accounts.update(cx, |accounts, cx| {
            accounts.sync_launch_accounts(*event.payload(), cx)
        });
    }
}
