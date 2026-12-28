// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Receipt and notification types for the account view and launch resolution.

use super::{DesktopEvents, RequestCompletion, RootScope, publish_reserved};
use axlauncher_event::{
    EventCategory, EventOrigin, EventPayload, EventScope, LifecyclePhase, Reservation, ReserveError,
};
use std::num::NonZeroU16;
use uuid::Uuid;

/// An accepted account snapshot changed the view within the current desktop session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountSessionApplied {
    Initialized { root: RootScope, revision: u64 },
    Snapshot { root: RootScope, revision: u64 },
}

impl EventPayload for AccountSessionApplied {
    const PROCESSORS: axlauncher_event::EventProcessors<Self> =
        axlauncher_event::EventProcessors::WITH_HANDLE_HOOKS;
    const CATEGORY: EventCategory = EventCategory::Account;
    const PHASE: LifecyclePhase = LifecyclePhase::Observed;
    const SCHEMA_VERSION: NonZeroU16 = crate::desktop::EVENT_SCHEMA_VERSION;
}

/// Tracks the last account root accepted into the view across service replacements.
#[derive(Default)]
pub struct AccountRootSession(Option<RootScope>);

impl AccountRootSession {
    pub fn reserve_snapshot(events: &DesktopEvents) -> Result<AccountSnapshotSlot, ReserveError> {
        Ok(AccountSnapshotSlot(events.try_reserve(EventScope::System)?))
    }
}

/// Capacity held while the view waits for a credential-free account snapshot.
pub struct AccountSnapshotSlot(Reservation);

impl AccountSnapshotSlot {
    pub fn applied(
        self,
        session: &mut AccountRootSession,
        root: RootScope,
        revision: u64,
        changed: bool,
    ) {
        let change = if session.0 != Some(root) {
            session.0 = Some(root);
            AccountSessionApplied::Initialized { root, revision }
        } else if changed {
            AccountSessionApplied::Snapshot { root, revision }
        } else {
            return;
        };
        let event = self.0.envelope(EventOrigin::System, change, None);
        publish_reserved(self.0, event);
    }
}

/// A desktop account request has finished and its caller can consume the result.
#[derive(Clone, Copy)]
pub struct AccountRequestSettled;

impl EventPayload for AccountRequestSettled {
    const PROCESSORS: axlauncher_event::EventProcessors<Self> =
        axlauncher_event::EventProcessors::WITH_HANDLE_HOOKS;
    const CATEGORY: EventCategory = EventCategory::Account;
    const PHASE: LifecyclePhase = LifecyclePhase::Completed;
    const SCHEMA_VERSION: NonZeroU16 = crate::desktop::EVENT_SCHEMA_VERSION;
}

impl AccountRequestSettled {
    pub fn reserve(events: &DesktopEvents) -> Result<RequestCompletion<Self>, ReserveError> {
        RequestCompletion::reserve(events, Self)
    }
}

/// Account resolution finished and the matching account handle can load a fresh snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaunchAccountSettled(pub(in crate::desktop) Uuid);

impl LaunchAccountSettled {
    pub const fn session(self) -> Uuid {
        self.0
    }
}

impl EventPayload for LaunchAccountSettled {
    const PROCESSORS: axlauncher_event::EventProcessors<Self> =
        axlauncher_event::EventProcessors::WITH_HANDLE_HOOKS;
    const CATEGORY: EventCategory = EventCategory::Account;
    const PHASE: LifecyclePhase = LifecyclePhase::Observed;
    const SCHEMA_VERSION: NonZeroU16 = crate::desktop::EVENT_SCHEMA_VERSION;
}

impl RequestCompletion<AccountRequestSettled> {
    /// The desktop runtime can finish terminal delivery after the last window closes.
    pub fn start<T: Send + 'static>(
        self,
        runtime: crate::desktop::DesktopRuntime,
        request: impl Future<Output = T> + Send + 'static,
    ) -> impl Future<Output = Result<T, String>> {
        let task = runtime.0.spawn(self.run(request));
        async move {
            task.await
                .map_err(|_| "Account request interrupted. Please retry.".to_owned())
        }
    }
}
