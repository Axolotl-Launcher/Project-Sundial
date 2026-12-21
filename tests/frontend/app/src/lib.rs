// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::mpsc;

use axlauncher_core::desktop::{
    events::DesktopEvents,
    instance_discovery::discover_roots,
    instance_settings::{self, EditCancellation, InstanceTarget},
    settings::SettingsSnapshot,
};
use axlauncher_state::profile::{self, Game};
use axlauncher_storage::{DataDir, DataPath};

use super::*;

pub(crate) fn commit_profile_rename(data: &DataDir, events: &DesktopEvents, name: &str) {
    let profiles = data.path(DataPath::Profiles);
    let directory = profile::create(profiles, "Original", Game::new("1.21.11")).unwrap();
    let discovery = profile::discover(profiles);
    let entry = discovery
        .instances
        .iter()
        .find(|entry| entry.directory == directory)
        .unwrap();
    let target = InstanceTarget::new(entry, data);
    instance_settings::rename(data, events, &target, name, &EditCancellation::default()).unwrap();
}

pub(crate) fn scan_instances(
    paths: Option<&DataDir>,
    settings: Option<&SettingsSnapshot>,
) -> Vec<(InstanceRoot, InstanceDiscovery)> {
    discover_roots(paths, SettingsSnapshot::instance_roots(settings))
}

#[test]
fn app_exit_runs_worker_reaping_before_the_final_log_flush() {
    let (reaped, reaped_rx) = mpsc::channel();
    let reaper = std::thread::spawn(move || reaped.send(()).unwrap());
    let (flushed, flushed_rx) = mpsc::channel();

    finish_app_exit(Some(reaper), move || {
        assert_eq!(reaped_rx.try_recv(), Ok(()));
        flushed.send(()).unwrap();
    });

    assert_eq!(flushed_rx.try_recv(), Ok(()));
}
