// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex, PoisonError};

use uuid::Uuid;

use super::DesktopEvents;

/// Keeps one shutdown hook registered until every holder is dropped.
#[derive(Clone)]
pub(in crate::desktop) struct ShutdownHook {
    _inner: Arc<ShutdownHookInner>,
}

struct ShutdownHookInner {
    id: Uuid,
    hooks: Arc<Mutex<std::collections::HashMap<Uuid, Box<dyn Fn() + Send + Sync>>>>,
}

impl Drop for ShutdownHookInner {
    fn drop(&mut self) {
        self.hooks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.id);
    }
}

fn run_shutdown_hook(hook: impl FnOnce()) {
    if std::panic::catch_unwind(AssertUnwindSafe(hook)).is_err() {
        tracing::error!("desktop service shutdown hook panicked");
    }
}

impl DesktopEvents {
    /// Registers a non-blocking service cancellation hook run at shutdown.
    /// Dropping the returned guard removes the hook before shutdown.
    pub(in crate::desktop) fn register_shutdown(
        &self,
        hook: impl Fn() + Send + Sync + 'static,
    ) -> ShutdownHook {
        let id = Uuid::new_v4();
        self.shutdown_hooks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id, Box::new(hook));
        ShutdownHook {
            _inner: Arc::new(ShutdownHookInner {
                id,
                hooks: Arc::clone(&self.shutdown_hooks),
            }),
        }
    }

    /// Signals registered service hooks without waiting for them to settle.
    pub(super) fn run_shutdown_hooks(&self) {
        let hooks: Vec<_> = self
            .shutdown_hooks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drain()
            .map(|(_, hook)| hook)
            .collect();
        for hook in hooks {
            run_shutdown_hook(hook);
        }
    }
}
