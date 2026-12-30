//! Process lifecycle ports for the independent desktop host.

use std::io;

use axlauncher_observability::ShutdownReport;
use axlauncher_storage::{DataDir, DataPath};

use crate::desktop::{
    bootstrap::StartupSnapshot,
    composition::DesktopComposition,
    events::{DesktopEventStartupError, DesktopLifecycle},
};

pub use axlauncher_storage::protocol::register as register_protocol;

/// Consume protocol launches before desktop startup and logging.
pub fn protocol_activation() -> Option<bool> {
    let mut args = std::env::args_os().skip(1);
    let value = args.next()?;
    let link = value.to_str()?;
    if !link.get(..8)?.eq_ignore_ascii_case("axolotl:") {
        return None;
    }
    Some(args.next().is_none() && axlauncher_accounts::external::forward_callback(link))
}

/// The resolved launcher data directory passed through the bootstrap boundary.
pub type DataDirectory = DataDir;

/// The launcher data directory selected by the environment.
pub fn data_dir_from_environment() -> io::Result<DataDirectory> {
    DataDir::startup()
}

/// Starts main-process file logging under the resolved data snapshot.
pub fn initialize_logging(paths: &io::Result<DataDirectory>) {
    let result = match paths {
        Ok(paths) => {
            axlauncher_observability::init_main_from_environment(paths.path(DataPath::Logs))
        }
        Err(error) => {
            eprintln!("Could not resolve the launcher data directory: {error}");
            axlauncher_observability::init_from_environment()
        }
    };
    if let Err(error) = result {
        eprintln!("Could not initialize logging: {error}");
    }
}

/// Flushes and joins the desktop file sink. Repeated calls are harmless.
pub fn shutdown_logging() -> bool {
    finish_logging(axlauncher_observability::shutdown(), false)
}

/// Flushes logging after the packaged smoke and requires an active file sink.
pub fn shutdown_logging_for_smoke() -> bool {
    finish_logging(axlauncher_observability::shutdown(), true)
}

fn finish_logging(report: Option<ShutdownReport>, require_sink: bool) -> bool {
    match report {
        Some(report) if report.timed_out => {
            eprintln!("axlauncher file logging: desktop shutdown timed out");
            false
        }
        Some(_) => true,
        None if require_sink => {
            eprintln!("axlauncher file logging: smoke mode started no file sink");
            false
        }
        None => true,
    }
}

/// Starts the desktop event lifecycle and observes the startup stages.
// no-trace: delegates to desktop composition startup; lifecycle stages own the startup observations.
pub fn start(
    paths: io::Result<DataDirectory>,
) -> Result<(StartupSnapshot, DesktopLifecycle), DesktopEventStartupError> {
    DesktopComposition::desktop(paths).start()
}
