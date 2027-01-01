// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use axlauncher_lab_minecraft::Resources;
use axlauncher_single_flight::{SingleFlight, SingleFlightError};
use axlauncher_storage::{LabMinecraft, cached_lab_minecraft};

use super::data::DataRoot;

pub struct Bundle {
    _storage: LabMinecraft,
    resources: Resources,
}

impl Bundle {
    // no-trace: Pure accessor over an already opened bundle.
    pub fn resources(&self) -> &Resources {
        &self.resources
    }
}

const SINGLE_FLIGHT_WAIT_TIMEOUT: Duration = Duration::from_secs(30);

static LIVE: LazyLock<SingleFlight<(PathBuf, PathBuf), Bundle>> = LazyLock::new(SingleFlight::new);

// no-trace: On-demand cache facade with bounded diagnostics, not a business command.
pub fn bundle(root: &DataRoot) -> Result<Arc<Bundle>, String> {
    let key = (root.identity().to_path_buf(), root.cache().to_path_buf());
    LIVE.get_or_init(key, SINGLE_FLIGHT_WAIT_TIMEOUT, || {
        let storage = cached_lab_minecraft(&root.0).map_err(|error| error.to_string())?;
        Ok(Arc::new(Bundle {
            resources: Resources::open(storage.root()),
            _storage: storage,
        }))
    })
    .map_err(|error| match error {
        SingleFlightError::Init(message) => message,
        SingleFlightError::WaitTimeout => {
            "lab minecraft bundle initialization is busy in another thread".to_owned()
        }
        SingleFlightError::LeaderFailed => {
            "lab minecraft bundle initialization failed in another thread".to_owned()
        }
        SingleFlightError::LeaderPanicked => {
            "lab minecraft bundle initialization panicked".to_owned()
        }
    })
}

#[cfg(test)]
#[path = "../../../tests/backend/core/src/desktop_lab_minecraft.rs"]
mod tests;
