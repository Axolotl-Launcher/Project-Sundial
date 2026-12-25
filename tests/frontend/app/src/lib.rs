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

#[test]
fn a_second_start_loads_every_bundled_weight_without_decoding() -> std::io::Result<()> {
    let root = tempfile::tempdir()?;
    let startup = Loaded {
        paths: Some(DataDir::isolated(root.path())?.into()),
        settings: None,
        notice: None,
    };
    let ((), faces) = prepare_ui(|| startup.load_fonts(fonts::DIGESTS, fonts::decode), || ());
    let faces = faces?;
    assert_eq!(faces.len(), fonts::DIGESTS.len());
    drop(faces);
    let cached = startup.load_fonts(fonts::DIGESTS, || {
        Err(std::io::Error::other("unexpected font decompression"))
    })?;
    assert_eq!(cached.len(), fonts::DIGESTS.len());
    Ok(())
}

#[test]
fn font_preparation_overlaps_main_thread_setup_and_preserves_load_errors() {
    let main = std::thread::current().id();
    let (started, worker) = mpsc::channel();
    let (created, ready) = mpsc::channel();
    let ready = std::sync::Mutex::new(ready);
    let timeout = std::time::Duration::from_secs(5);
    let (thread, faces) = prepare_ui(
        || {
            started.send(std::thread::current().id()).unwrap();
            ready.lock().unwrap().recv_timeout(timeout).unwrap();
            Err(std::io::ErrorKind::InvalidData.into())
        },
        || {
            let worker = worker.recv_timeout(timeout).unwrap();
            assert_eq!(std::thread::current().id(), main);
            created.send(()).unwrap();
            worker
        },
    );
    assert_ne!(thread, main);
    assert_eq!(faces.unwrap_err().kind(), std::io::ErrorKind::InvalidData);
}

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

#[test]
fn pending_workspace_move_opens_the_main_window_after_in_memory_font_setup() -> gpui::Result<()> {
    use axlauncher_state::locations::{WorkspaceAction, WorkspaceChange, update_locations};
    use axlauncher_storage::RunMode;
    use gpui::TestAppContext;
    use std::time::{Duration, Instant};

    let temp = tempfile::tempdir()?;
    let config = temp.path().join("launcher");
    let from = config.join(".axolotl");
    let to = temp.path().join("next workspace");
    let data = DataDir::from_resolved_roots(
        RunMode::Installed,
        config.clone(),
        from.clone(),
        config.join("cache"),
        temp.path().join("tmp"),
    )?;
    std::fs::create_dir_all(from.join("profiles"))?;
    update_locations(&data, |locations| {
        locations.change_workspace(WorkspaceChange::Request {
            from,
            to: to.clone(),
            action: WorkspaceAction::Move,
        });
        Ok(())
    })?;
    let (snapshot, lifecycle) = axlauncher_core::host_bootstrap::start(Ok(data))?;
    let client = snapshot.relocation.unwrap();
    assert!(snapshot.state.paths.is_none());
    let (app, faces) = prepare_ui(
        || snapshot.state.load_fonts(fonts::DIGESTS, fonts::decode),
        TestAppContext::single,
    );
    assert_eq!(faces.as_ref().unwrap().len(), fonts::DIGESTS.len());
    let lifecycle = Rc::new(RefCell::new(lifecycle));
    let initial = app.update(|cx| {
        Palette::Dark.install_with_fonts(cx, faces);
        workspace_relocation::open(
            cx,
            client,
            &snapshot.events,
            lifecycle.clone(),
            Rc::new(|| {}),
        );
        cx.windows()[0]
    });
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        app.run_until_parked();
        let windows = app.read(|cx| cx.windows());
        if windows.len() == 1 && windows[0] != initial {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "workspace move did not reach the main window"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(to.join("profiles").is_dir());
    app.quit();
    Ok(())
}
