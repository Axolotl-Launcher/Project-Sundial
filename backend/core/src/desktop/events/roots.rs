// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Identity and serialized state versions for desktop event roots.

use std::num::NonZeroU64;
use std::path::PathBuf;
use std::sync::{
    Arc, Mutex, MutexGuard,
    atomic::{AtomicU64, Ordering},
};
use tokio::sync::Mutex as AsyncMutex;
use uuid::Uuid;

use super::EventScope;

/// Opaque identity of a managed root for the lifetime of a desktop session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RootScope(Uuid);

impl RootScope {
    pub(in crate::desktop) fn new(id: Uuid) -> Self {
        Self(id)
    }

    // no-trace: pure identity projection of the managed root scope.
    pub const fn event_scope(self) -> EventScope {
        EventScope::Root(self.0)
    }
}

pub(in crate::desktop) struct RootEvents {
    scope: RootScope,
    instance_commit: Mutex<()>,
    state_version: AtomicU64,
    account_commit: Arc<AsyncMutex<()>>,
}

/// Serializes instance root commits while an instance change is active.
#[derive(Debug)]
pub(in crate::desktop) struct InstanceCommitOrder<'a> {
    _guard: MutexGuard<'a, ()>,
}

#[derive(PartialEq, Eq, Hash)]
pub(in crate::desktop) enum EventRoot {
    Accounts(Option<PathBuf>),
    Data(PathBuf),
    Profiles(PathBuf),
}

impl RootEvents {
    pub(in crate::desktop) fn new() -> Self {
        Self {
            scope: RootScope::new(Uuid::new_v4()),
            instance_commit: Mutex::new(()),
            state_version: AtomicU64::new(0),
            account_commit: Arc::default(),
        }
    }

    pub(in crate::desktop) fn scope(&self) -> RootScope {
        self.scope
    }

    pub(in crate::desktop) fn order_instance_commits(&self) -> InstanceCommitOrder<'_> {
        InstanceCommitOrder {
            _guard: self
                .instance_commit
                .lock()
                .expect("desktop instance commits"),
        }
    }

    pub(in crate::desktop) fn account_commit(&self) -> Arc<AsyncMutex<()>> {
        Arc::clone(&self.account_commit)
    }

    pub(in crate::desktop) fn state_version(&self) -> Option<NonZeroU64> {
        NonZeroU64::new(self.state_version.load(Ordering::Acquire))
    }

    /// Advances the scope's version inside its serialized commit and publish sequence.
    pub(in crate::desktop) fn advance_state_version(&self) -> NonZeroU64 {
        let previous = self.state_version.fetch_add(1, Ordering::AcqRel);
        NonZeroU64::new(previous.wrapping_add(1)).unwrap_or_else(|| {
            axlauncher_observability::fatal("Desktop state version exhausted");
            std::process::abort();
        })
    }
}
