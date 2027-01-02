// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::atomic::{AtomicBool, Ordering};

static ENABLED: AtomicBool = AtomicBool::new(false);

pub fn enable() {
    ENABLED.store(true, Ordering::Relaxed);
}

pub(crate) fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub(crate) fn check_install() -> Result<(), String> {
    if enabled() {
        return Ok(());
    }
    Err("Game installation is not enabled in this process.".into())
}

#[cfg(target_os = "linux")]
pub use axlauncher_launch::take_drop_text;

pub fn dropped_server(read: impl FnOnce() -> Option<String>) -> Option<&'static str> {
    use axlauncher_observability::{OperationGuard, Outcome, TraceContext};
    if !enabled() {
        return None;
    }
    let guard = OperationGuard::new("accounts.inspect_drop", TraceContext::root());
    let server = {
        let _entered = guard.enter();
        read()
            .as_deref()
            .and_then(axlauncher_accounts::dropped_server)
    };
    guard.finish(if server.is_some() {
        Outcome::Success
    } else {
        Outcome::Rejected
    });
    server
}
