// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use axlauncher_network::DnsResolution;
use tokio::runtime::{Handle, Id};

static SESSIONS: LazyLock<Mutex<HashMap<Id, DnsHandle>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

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
