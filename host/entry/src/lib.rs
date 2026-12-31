// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_core::desktop::composition::DesktopComposition;
use axlauncher_core::desktop::events::{DesktopLifecycle, DesktopShutdown};
use axlauncher_core::host_bootstrap::{self as bootstrap, DataDirectory};
use std::cell::{Cell, RefCell};
use std::io;
use std::rc::Rc;

use axlauncher_worker::Images;

#[cfg(target_os = "linux")]
pub use axlauncher_core::desktop::system_access::take_drop_text;
#[cfg(target_os = "linux")]
pub use axlauncher_frontend::{DropRead, DropWindow, install_drop_reader};

pub fn run() -> std::process::ExitCode {
    if let Some(status) = Images.dispatch() {
        return status;
    }
    if let Some(accepted) = bootstrap::protocol_activation() {
        return if accepted {
            std::process::ExitCode::SUCCESS
        } else {
            std::process::ExitCode::FAILURE
        };
    }
    let paths = bootstrap::data_dir_from_environment();
    bootstrap::initialize_logging(&paths);
    #[cfg(feature = "logging-smoke")]
    if std::env::var_os("AXLAUNCHER_LOG_SMOKE").is_some() {
        return run_logging_smoke();
    }
    match run_desktop(paths) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(error = %error, "launcher startup failed");
            eprintln!("Could not start the launcher: {error}");
            bootstrap::shutdown_logging();
            std::process::ExitCode::FAILURE
        }
    }
}

fn run_desktop(paths: io::Result<DataDirectory>) -> io::Result<()> {
    if bootstrap::register_protocol().is_err() {
        tracing::warn!("Could not register the Axolotl URL handler. Manual sign-in is available.");
    }
    Images.configure();
    axlauncher_core::desktop::system_access::enable();
    let (desktop, lifecycle) =
        axlauncher_frontend::prepare(move || DesktopComposition::desktop(paths).start())?;
    let lifecycle = Rc::new(RefCell::new(lifecycle));
    let shutdown = Rc::new(Cell::new(None));
    axlauncher_frontend::run(desktop, Rc::clone(&lifecycle), Rc::clone(&shutdown), || {
        bootstrap::shutdown_logging();
    });
    finish_desktop(&lifecycle, &shutdown);
    Ok(())
}

fn finish_desktop(lifecycle: &RefCell<DesktopLifecycle>, shutdown: &Cell<Option<DesktopShutdown>>) {
    let reaper = shutdown
        .take()
        .or_else(|| lifecycle.borrow_mut().begin_shutdown());
    if let Some(reaper) = reaper {
        reaper.finish();
    }
    bootstrap::shutdown_logging();
}

#[cfg(feature = "logging-smoke")]
fn run_logging_smoke() -> std::process::ExitCode {
    tracing::info!(target: "axlauncher_core::smoke", "main file logging smoke started");
    tracing::info!(
        target: "axlauncher_frontend::smoke",
        "desktop module split is active"
    );
    tracing::info!(target: "axlauncher_core::smoke", "main file logging smoke stopped");
    if bootstrap::shutdown_logging_for_smoke() {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    }
}
