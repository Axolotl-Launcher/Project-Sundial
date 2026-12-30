use crate::native::{self, WORKER_ARGUMENT};
use axlauncher_storage::launcher_executable;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Clone, Copy)]
pub struct Images;
impl Images {
    pub fn configure(self) {
        let executable = launcher_executable()
            .map_err(|error| format!("Could not locate the launcher: {error}"));
        self.configure_services(executable);
    }

    pub fn configure_for_executable(self, executable: PathBuf) {
        self.configure_services(Ok(executable));
    }

    fn configure_services(self, executable: Result<PathBuf, String>) {
        crate::seed_map::configure(executable);
    }

    pub fn begin_shutdown() -> WorkerShutdown {
        crate::seed_map::close();
        WorkerShutdown
    }

    pub fn dispatch(self) -> Option<ExitCode> {
        let mut arguments = std::env::args_os().skip(1);
        if arguments.next().as_deref() != Some(OsStr::new(WORKER_ARGUMENT)) {
            return None;
        }
        let result = self.run_worker(arguments);
        Some(if result == 0 {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        })
    }

    fn run_worker(self, mut arguments: impl Iterator<Item = std::ffi::OsString>) -> i32 {
        let (Some(kind), Some(path), None) = (arguments.next(), arguments.next(), arguments.next())
        else {
            return crate::server::startup_failed("invalid worker arguments");
        };
        let image = crate::seed_map::IMAGE;
        if !image.matches(&kind) {
            return crate::server::startup_failed("unknown embedded worker");
        };
        native::run(image, Path::new(&path)).unwrap_or_else(crate::server::startup_failed)
    }
}

pub struct WorkerShutdown;
impl WorkerShutdown {
    pub fn reap(self) {
        crate::seed_map::reap();
    }
}

#[cfg(all(test, target_os = "linux"))]
#[path = "../../../../tests/backend/workers/host/src/bootstrap.rs"]
mod tests;
