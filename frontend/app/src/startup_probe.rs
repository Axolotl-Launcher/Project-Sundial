// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#[cfg(feature = "startup-probe")]
use std::io;
#[cfg(feature = "startup-probe")]
use std::path::PathBuf;

#[cfg(feature = "startup-probe")]
use axlauncher_ui::kit;

pub struct StartupProbe {
    #[cfg(feature = "startup-probe")]
    marker: PathBuf,
}

#[cfg(feature = "startup-probe")]
impl StartupProbe {
    pub fn new(marker: PathBuf) -> Self {
        Self { marker }
    }

    pub(crate) fn complete(self, cx: &mut kit::AsyncApp) {
        if let Err(error) = self.announce() {
            tracing::error!(%error, "could not write the startup probe marker");
        }
        cx.update(|cx| cx.quit());
    }

    fn announce(&self) -> io::Result<()> {
        std::fs::write(&self.marker, b"ready")
    }
}

#[cfg(all(test, feature = "startup-probe"))]
#[path = "../../../tests/frontend/app/src/startup_probe.rs"]
mod tests;
