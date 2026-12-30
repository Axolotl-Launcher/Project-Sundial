// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Whether this process may reach the public internet and scan the machine.

use std::sync::atomic::{AtomicBool, Ordering};

static ENABLED: AtomicBool = AtomicBool::new(false);

/// Lets this process reach Modrinth, install game files and scan for Java.
///
/// The desktop host enables it at startup. Embedders and tests stay offline
/// unless they opt in, so they never depend on the network or local disks.
pub fn enable() {
    ENABLED.store(true, Ordering::Relaxed);
}

pub(crate) fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Rejects network installs in a process that has not enabled system access.
pub(crate) fn check_install() -> Result<(), String> {
    if enabled() {
        return Ok(());
    }
    Err("Game installation is not enabled in this process.".into())
}

/// GPUI exposes files only. Resolve the native drop on the background executor,
/// keeping untrusted text out of UI state and event payloads.
pub fn dropped_server(window: Option<u32>) -> Option<&'static str> {
    #[cfg(target_os = "linux")]
    {
        if !enabled() {
            return None;
        }
        use axlauncher_observability::{OperationGuard, Outcome, TraceContext};
        let window = window?;
        let guard = OperationGuard::new("accounts.inspect_drop", TraceContext::root());
        let server = {
            let _entered = guard.enter();
            axlauncher_launch::take_drop_text(window)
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
    #[cfg(not(target_os = "linux"))]
    {
        let _window = window;
        None
    }
}
