// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Session-scoped DNS resolution choices shared with content and worker clients.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use axlauncher_network::DnsResolution;
use tokio::runtime::{Handle, Id};

static SESSIONS: LazyLock<Mutex<HashMap<Id, DnsHandle>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// The DNS choice for one desktop session.
#[derive(Clone)]
pub(crate) struct DnsHandle(Arc<AtomicBool>);

impl Default for DnsHandle {
    fn default() -> Self {
        Self(Arc::new(AtomicBool::new(true)))
    }
}

impl DnsHandle {
    // no-trace: updates the session DNS preference.
    pub(crate) fn configure(&self, resolution: DnsResolution) {
        self.0
            .store(resolution == DnsResolution::System, Ordering::Release);
    }

    // no-trace: reads the session DNS preference.
    pub(crate) fn resolution(&self) -> DnsResolution {
        if self.0.load(Ordering::Acquire) {
            DnsResolution::System
        } else {
            DnsResolution::Doh
        }
    }

    /// Associates this preference with the runtime that runs session work.
    // no-trace: binds the DNS preference to a runtime identity.
    pub(crate) fn bind(&self, runtime: &Handle) -> DnsBinding {
        let id = runtime.id();
        SESSIONS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id, self.clone());
        DnsBinding { id }
    }
}

/// Removes a session preference when its runtime owner drops.
pub(crate) struct DnsBinding {
    id: Id,
}

impl Drop for DnsBinding {
    fn drop(&mut self) {
        SESSIONS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.id);
    }
}

/// The DNS choice for the session running on the current Tokio runtime.
// no-trace: reads the DNS preference for the current runtime.
pub(crate) fn current() -> DnsResolution {
    let Ok(handle) = Handle::try_current() else {
        return DnsResolution::Doh;
    };
    SESSIONS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&handle.id())
        .map_or(DnsResolution::Doh, DnsHandle::resolution)
}
