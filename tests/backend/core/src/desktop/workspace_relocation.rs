// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::desktop::{
    bootstrap,
    events::DesktopLifecycle,
    java::test_runtime,
    settings::{SettingsClient, SettingsRequest},
};
use axlauncher_storage::{DataPath, WorkspaceDestination, workspace_destination};
use std::fs;
use std::path::PathBuf;

struct Fixture {
    data: DataDir,
    from: PathBuf,
    to: PathBuf,
    _directory: tempfile::TempDir,
}

impl Fixture {
    fn new(action: WorkspaceAction) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let config = directory.path().join("launcher");
        let from = config.join(".axolotl");
        let to = directory.path().join("next workspace");
        let data = DataDir::from_resolved_roots(
            axlauncher_storage::RunMode::Installed,
            config.clone(),
            from.clone(),
            config.join("cache"),
            directory.path().join("tmp"),
        )
        .unwrap();
        fs::create_dir_all(from.join("profiles")).unwrap();
        update_locations(&data, |locations| {
            locations.change_workspace(WorkspaceChange::Request {
                from: from.clone(),
                to: to.clone(),
                action,
            });
            Ok(())
        })
        .unwrap();
        Self {
            data,
            from,
            to,
            _directory: directory,
        }
    }

    fn complete_move(&self, destination: &Path) -> DataDir {
        let mut lifecycle = DesktopLifecycle::start().unwrap();
        let startup = bootstrap::initialize(&mut lifecycle, Ok(self.data.clone()));
        let client = startup.relocation.unwrap();
        assert_eq!(client.destination(), destination);
        let result = futures::executor::block_on(client.start(Arc::default())).unwrap();
        let WorkspaceRelocationResult::Completed { data, notice } = result else {
            panic!("workspace move was cancelled");
        };
        assert_eq!(notice, None);
        assert_eq!(data.path(DataPath::Workspace), destination);
        assert!(load_locations(&data).unwrap().pending_workspace().is_none());
        data
    }
}

const CLIENTS: [&str; 2] = [
    "multiplayer/terracotta/terracotta.exe",
    "multiplayer/sakurafrp/frpc.exe",
];

fn install_clients(workspace: &Path) {
    for name in CLIENTS {
        let image = workspace.join(name);
        fs::create_dir_all(image.parent().unwrap()).unwrap();
        fs::write(image, name).unwrap();
    }
}

#[test]
fn moving_away_and_back_keeps_both_multiplayer_clients_in_the_default_workspace() {
    let fixture = Fixture::new(WorkspaceAction::Move);
    install_clients(&fixture.from);
    let profile = "profiles/solo/profile.json";
    fs::create_dir(fixture.from.join("profiles/solo")).unwrap();
    fs::write(fixture.from.join(profile), b"{}").unwrap();

    let data = fixture.complete_move(&fixture.to);
    assert!(!fixture.from.join("profiles").exists());
    assert_eq!(fs::read(fixture.to.join(profile)).unwrap(), b"{}");
    assert!(!fixture.to.join("multiplayer").exists());
    for name in CLIENTS {
        assert_eq!(fs::read_to_string(fixture.from.join(name)).unwrap(), name);
    }
    assert!(matches!(
        workspace_destination(&data, &fixture.from),
        Ok(WorkspaceDestination::Move)
    ));

    let lifecycle = DesktopLifecycle::start().unwrap();
    let settings = SettingsClient::new(data, &lifecycle.events());
    let request = settings.submit(SettingsRequest::Workspace(None));
    let commit = futures::executor::block_on(request).unwrap().unwrap();
    let pending = commit.payload().snapshot().pending_workspace().unwrap();
    assert_eq!(pending.action(), WorkspaceAction::Move);
    assert_eq!(pending.from(), fixture.to);
    assert_eq!(pending.to(), fixture.from);

    fixture.complete_move(&fixture.from);
    assert!(!fixture.to.exists());
    assert_eq!(fs::read(fixture.from.join(profile)).unwrap(), b"{}");
    for name in CLIENTS {
        assert_eq!(fs::read_to_string(fixture.from.join(name)).unwrap(), name);
    }
}

#[test]
fn only_the_default_workspace_can_receive_a_move_alongside_multiplayer_clients() {
    let fixture = Fixture::new(WorkspaceAction::Move);
    fs::remove_dir(fixture.from.join("profiles")).unwrap();
    install_clients(&fixture.from);
    fs::create_dir(fixture.from.join("unrelated")).unwrap();
    assert!(workspace_destination(&fixture.data, &fixture.from).is_err());
    fs::rename(
        fixture.from.join("unrelated"),
        fixture.from.join("multiplayer/unrelated"),
    )
    .unwrap();
    assert!(workspace_destination(&fixture.data, &fixture.from).is_err());

    install_clients(&fixture.to);
    assert!(workspace_destination(&fixture.data, &fixture.to).is_err());
}

#[test]
fn startup_activates_a_switch_and_keeps_both_workspaces() {
    let fixture = Fixture::new(WorkspaceAction::Switch);
    fs::create_dir_all(fixture.to.join("profiles")).unwrap();
    let mut lifecycle = DesktopLifecycle::start().unwrap();
    let startup = bootstrap::initialize(&mut lifecycle, Ok(fixture.data.clone()));
    assert!(startup.relocation.is_none());
    assert_eq!(startup.state.paths.unwrap().workspace(), fixture.to);
    assert!(fixture.from.is_dir());
    assert!(
        load_locations(&fixture.data)
            .unwrap()
            .pending_workspace()
            .is_none()
    );
}

#[test]
fn startup_defers_discovery_until_the_move_rebases_managed_java() {
    let fixture = Fixture::new(WorkspaceAction::Move);
    let component = fixture
        .data
        .path(DataPath::JavaVersions)
        .join("java-runtime-delta");
    let java = test_runtime(&component, 21);
    fs::write(
        axlauncher_storage::DirectoryDocument::RuntimeReceipt.path(&component),
        b"{}",
    )
    .unwrap();
    axlauncher_state::javas::update(&fixture.data, |catalog| catalog.add(java.clone(), 21))
        .unwrap();
    let mut lifecycle = DesktopLifecycle::start().unwrap();
    let startup = bootstrap::initialize(&mut lifecycle, Ok(fixture.data.clone()));
    assert!(startup.instances.is_empty());
    let client = startup.relocation.unwrap();
    let result = futures::executor::block_on(client.start(Arc::default())).unwrap();
    let WorkspaceRelocationResult::Completed { data, notice: None } = result else {
        panic!("workspace should complete without a notice");
    };
    let startup = bootstrap::finish_relocation(&mut lifecycle, data, None);
    assert_eq!(startup.state.paths.unwrap().workspace(), fixture.to);
    assert!(!fixture.from.exists());
    let catalog = axlauncher_state::javas::load(&fixture.data).unwrap();
    assert!(
        catalog.contains(&axlauncher_storage::rebase(&java, &fixture.from, &fixture.to).unwrap())
    );
    assert!(!catalog.contains(&java));
}

#[test]
fn a_busy_game_keeps_the_pending_move_and_the_original_workspace() {
    let fixture = Fixture::new(WorkspaceAction::Move);
    let game = axlauncher_storage::lock_workspace(
        &fixture.data,
        axlauncher_storage::WorkspaceAccess::Shared,
    )
    .unwrap();
    let marker = axlauncher_storage::GameMarker::new(&fixture.data, uuid::Uuid::new_v4());
    let _child = crate::marked_child::MarkedChild::spawn(&marker.jvm_argument());
    drop(game);
    let mut lifecycle = DesktopLifecycle::start().unwrap();
    let startup = bootstrap::initialize(&mut lifecycle, Ok(fixture.data.clone()));
    let result = futures::executor::block_on(startup.relocation.unwrap().start(Arc::default()));
    assert!(matches!(result, Err(error) if error.is_busy()));
    assert!(fixture.from.is_dir());
    assert!(!fixture.to.exists());
    assert!(
        load_locations(&fixture.data)
            .unwrap()
            .pending_workspace()
            .is_some()
    );
}

#[test]
fn cancelling_before_publication_clears_pending_and_opens_the_original_workspace() {
    let fixture = Fixture::new(WorkspaceAction::Move);
    let mut lifecycle = DesktopLifecycle::start().unwrap();
    let startup = bootstrap::initialize(&mut lifecycle, Ok(fixture.data.clone()));
    let client = startup.relocation.unwrap();
    let result =
        futures::executor::block_on(client.start(Arc::new(AtomicBool::new(true)))).unwrap();
    let WorkspaceRelocationResult::Cancelled { data } = result else {
        panic!("move should cancel");
    };
    let startup = bootstrap::finish_relocation(&mut lifecycle, data, None);
    assert_eq!(startup.state.paths.unwrap().workspace(), fixture.from);
    assert!(
        load_locations(&fixture.data)
            .unwrap()
            .pending_workspace()
            .is_none()
    );
}

#[test]
fn startup_recovers_a_published_move_before_its_locations_commit() {
    let fixture = Fixture::new(WorkspaceAction::Move);
    axlauncher_storage::relocate_tree(&fixture.from, &fixture.to, |_| {}, &AtomicBool::new(false))
        .unwrap();
    let mut lifecycle = DesktopLifecycle::start().unwrap();
    let startup = bootstrap::initialize(&mut lifecycle, Ok(fixture.data.clone()));
    let client = startup.relocation.unwrap();
    let result = futures::executor::block_on(client.start(Arc::default())).unwrap();
    assert!(matches!(
        result,
        WorkspaceRelocationResult::Completed { notice: None, .. }
    ));
    let locations = load_locations(&fixture.data).unwrap();
    assert_eq!(locations.workspace(), Some(fixture.to.as_path()));
    assert!(locations.pending_workspace().is_none());
    assert!(!fixture.from.exists());
}

#[test]
fn relocation_created_after_shutdown_is_cancelled() {
    let fixture = Fixture::new(WorkspaceAction::Move);
    let mut lifecycle = DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let pending = load_locations(&fixture.data)
        .unwrap()
        .pending_workspace()
        .cloned()
        .unwrap();
    let client = WorkspaceRelocationClient::new(fixture.data.clone(), pending, events);
    let shutdown = lifecycle.begin_shutdown().unwrap();
    let result = futures::executor::block_on(client.start(Arc::default())).unwrap();
    let WorkspaceRelocationResult::Cancelled { data } = result else {
        panic!("relocation started after shutdown should be cancelled");
    };
    shutdown.join().unwrap();
    assert_eq!(data.path(DataPath::Workspace), fixture.from);
    assert!(!fixture.to.exists());
}

#[test]
fn startup_retries_cleanup_after_the_destination_becomes_active() {
    let fixture = Fixture::new(WorkspaceAction::Move);
    axlauncher_storage::relocate_tree(&fixture.from, &fixture.to, |_| {}, &AtomicBool::new(false))
        .unwrap();
    update_locations(&fixture.data, |locations| {
        assert!(locations.change_workspace(WorkspaceChange::Published));
        Ok(())
    })
    .unwrap();

    let mut lifecycle = DesktopLifecycle::start().unwrap();
    let startup = bootstrap::initialize(&mut lifecycle, Ok(fixture.data.clone()));
    let client = startup.relocation.unwrap();
    assert!(client.is_cleanup());
    let result = futures::executor::block_on(client.start(Arc::default())).unwrap();
    let WorkspaceRelocationResult::Completed { data, notice: None } = result else {
        panic!("cleanup should complete without a notice");
    };
    assert_eq!(data.path(DataPath::Workspace), fixture.to);
    let locations = load_locations(&data).unwrap();
    assert_eq!(locations.workspace(), Some(fixture.to.as_path()));
    assert!(locations.pending_workspace().is_none());
    assert!(!axlauncher_storage::workspace_move_published(&fixture.from, &fixture.to).unwrap());
}
