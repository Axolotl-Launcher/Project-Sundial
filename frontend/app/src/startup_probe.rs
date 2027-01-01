// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#[cfg(feature = "startup-probe")]
use std::io;
#[cfg(feature = "startup-probe")]
use std::path::PathBuf;
#[cfg(feature = "startup-probe")]
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[cfg(feature = "startup-probe")]
use axlauncher_ui::kit;

pub struct StartupProbe {
    #[cfg(feature = "startup-probe")]
    marker: PathBuf,
    #[cfg(feature = "startup-probe")]
    failed: Arc<AtomicBool>,
}

#[cfg(feature = "startup-probe")]
impl StartupProbe {
    pub fn new(marker: PathBuf) -> Self {
        Self {
            marker,
            failed: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn failure_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.failed)
    }

    pub(crate) fn complete(self, cx: &mut kit::AsyncApp) {
        if let Err(error) = self.announce() {
            tracing::error!(%error, "could not write the startup probe marker");
        }
        cx.update(|cx| cx.quit());
    }

    fn announce(&self) -> io::Result<()> {
        let written = std::fs::write(&self.marker, b"ready");
        if written.is_err() {
            self.failed.store(true, Ordering::Release);
        }
        written
    }
}

#[cfg(all(test, feature = "startup-probe"))]
#[path = "../../../tests/frontend/app/src/startup_probe.rs"]
mod tests;
