// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use axlauncher_core::desktop::{
    downloads::TaskState,
    events::{DesktopLifecycle, ScopedSubscription, UiDelivery},
    installation::CreationArtwork,
    installation::{
        InstallEvent, InstallOutcome, InstallRequest, InstallState, InstallTarget, InstallTerminal,
    },
    instance_discovery::discover_root,
    instance_model::InstanceRoot,
    launching::{LaunchAttempt, LaunchFailure, LaunchJob, Player},
    settings::SettingsSnapshot,
    system_access,
};
use axlauncher_state::profile::{self, Game};
use axlauncher_storage::{DataDir, DataPath, GameAccess, VersionPath};

const VERSION: &str = "fixture-vanilla";
const DEADLINE: Duration = Duration::from_secs(15);

struct Fixture {
    lifecycle: DesktopLifecycle,
    data: DataDir,
    _root: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        system_access::enable();
        let root = tempfile::tempdir().unwrap();
        Self {
            lifecycle: DesktopLifecycle::start().unwrap(),
            data: DataDir::isolated(root.path()).unwrap(),
            _root: root,
        }
    }

    fn client(&self) -> PathBuf {
        self.data
            .game()
            .version_path(VERSION, VersionPath::ClientJar)
    }

    fn request(&self) -> InstallRequest {
        InstallRequest::new(
            &self.data,
            InstallTarget::for_game(&Game::new(VERSION)).unwrap(),
            SettingsSnapshot::download_options(None),
            &self.lifecycle.events(),
        )
        .unwrap()
    }

    fn observe(&self, request: &InstallRequest) -> Observation {
        let events = self.lifecycle.events();
        let (progress, states) = mpsc::channel();
        let (terminal, outcomes) = mpsc::channel();
        let progress = events
            .register_handle_hook::<InstallEvent>(
                request.scope(),
                "workspace-install-progress",
                move |event| {
                    progress.send(event.payload().state).unwrap();
                    UiDelivery::Delivered
                },
            )
            .unwrap();
        let completion = events
            .register_terminal_hook::<InstallTerminal>(
                request.terminal_id(),
                "workspace-install-result",
                move |event| {
                    terminal.send(event.payload().clone()).unwrap();
                    UiDelivery::Delivered
                },
            )
            .unwrap();
        Observation {
            _subscriptions: [progress, completion],
            states,
            outcomes,
        }
    }

    fn serve(&self) -> TcpListener {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let path = self
            .data
            .game()
            .version_path(VERSION, VersionPath::Document);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let manifest = serde_json::json!({
            "id": VERSION,
            "downloads": {"client": {
                "url": format!("http://{}/client.jar", listener.local_addr().unwrap()),
                "size": 3, "sha1": "a9993e364706816aba3e25717850c26c9cd0d89d"
            }}
        });
        fs::write(path, manifest.to_string()).unwrap();
        listener
    }

    fn launch(&self, directory: &Path) {
        let discovered = discover_root(&self.data, &InstanceRoot::Workspace);
        let entry = discovered
            .instances
            .iter()
            .find(|entry| entry.location().directory() == directory)
            .unwrap();
        let job = LaunchJob::for_instance(&self.data, entry, "Fixture".into(), None).unwrap();
        let attempt = LaunchAttempt::begin(job, &self.lifecycle.events()).unwrap();
        let result = attempt.run(
            Player::offline("Fixture"),
            SettingsSnapshot::download_options(None),
        );
        assert!(
            matches!(
                result,
                Err(LaunchFailure::Failed(_)
                    | LaunchFailure::StartupFailed(_)
                    | LaunchFailure::JavaRequired(_))
            ),
            "{result:?}"
        );
    }

    fn assert_unpublished(&self) {
        assert!(
            profile::discover(self.data.path(DataPath::Profiles))
                .instances
                .is_empty()
        );
        assert!(!self.client().exists());
    }
}

struct Observation {
    _subscriptions: [ScopedSubscription; 2],
    states: mpsc::Receiver<InstallState>,
    outcomes: mpsc::Receiver<InstallTerminal>,
}

impl Observation {
    fn assert_outcome(&self, expected: InstallOutcome) {
        assert_eq!(
            self.states.recv_timeout(DEADLINE).unwrap(),
            InstallState::Requested { retry: false }
        );
        assert_eq!(
            self.states.recv_timeout(DEADLINE).unwrap(),
            InstallState::Started
        );
        let terminal = self.outcomes.recv_timeout(DEADLINE).unwrap();
        assert_eq!(terminal.outcome(), expected, "{terminal:?}");
    }
}

fn client_request(listener: &TcpListener) -> TcpStream {
    let deadline = Instant::now() + DEADLINE;
    let mut stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < deadline, "no client download request");
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => panic!("accept fixture request: {error}"),
        }
    };
    stream.set_nonblocking(false).unwrap();
    stream.set_read_timeout(Some(DEADLINE)).unwrap();
    let mut request = BufReader::new(&stream).lines().map(Result::unwrap);
    assert_eq!(request.next().as_deref(), Some("GET /client.jar HTTP/1.1"));
    assert!(request.any(|line| line.is_empty()));
    stream
        .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\n")
        .unwrap();
    stream
}

#[test]
fn successful_install_publishes_the_resolved_workspace_profile() {
    let fixture = Fixture::new();
    let server = fixture.serve();
    let request = fixture.request();
    let observed = fixture.observe(&request);
    let directory = std::thread::scope(|scope| {
        let install = scope.spawn(move || request.install_new_workspace("Fresh instance"));
        let mut client = client_request(&server);
        fixture.assert_unpublished();
        client.write_all(b"abc").unwrap();
        install.join().unwrap().unwrap()
    });
    observed.assert_outcome(InstallOutcome::Ready);
    let profile = profile::read(&directory).unwrap().unwrap();
    assert_eq!(profile.game().unwrap().version_id.as_deref(), Some(VERSION));
    assert_eq!(fs::read(fixture.client()).unwrap(), b"abc");
}

#[test]
fn a_locked_game_file_makes_the_next_install_wait() {
    let fixture = Fixture::new();
    let server = fixture.serve();
    let lock = fixture.data.game().lock(GameAccess::Launch).unwrap();
    let request = fixture.request();
    let observed = fixture.observe(&request);
    let install = std::thread::spawn(move || request.install_new_workspace("Queued instance"));
    std::thread::sleep(Duration::from_millis(400));
    assert!(
        !install.is_finished(),
        "the queued install waits for the shared game files"
    );
    drop(lock);
    client_request(&server).write_all(b"abc").unwrap();
    let directory = install.join().unwrap().expect("queued install");
    observed.assert_outcome(InstallOutcome::Ready);
    assert!(directory.exists(), "{directory:?}");
}

#[test]
fn cancelling_a_queued_install_stops_it_while_it_waits_for_the_game_files() {
    let fixture = Fixture::new();
    let _lock = fixture.data.game().lock(GameAccess::Launch).unwrap();
    let request = fixture.request();
    let observed = fixture.observe(&request);
    let events = fixture.lifecycle.events();
    let center = events.download_center();
    let (done, finished) = mpsc::channel();
    let install = std::thread::spawn(move || {
        done.send(request.install_new_workspace("Queued instance"))
            .unwrap();
    });
    let deadline = Instant::now() + DEADLINE;
    let task_id = loop {
        let (_, tasks) = center.snapshot();
        if let Some(task) = tasks.iter().find(|task| task.cancellable()) {
            break task.id();
        }
        assert!(Instant::now() < deadline, "the queued install has no task");
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(center.cancel(task_id));
    let error = finished.recv_timeout(DEADLINE).unwrap().unwrap_err();
    install.join().unwrap();
    assert_eq!(error, "Installation cancelled.");
    observed.assert_outcome(InstallOutcome::Canceled);
    fixture.assert_unpublished();
}

#[test]
fn launch_repairs_a_missing_client_only_once() {
    let fixture = Fixture::new();
    let server = fixture.serve();
    let directory = profile::create(
        fixture.data.path(DataPath::Profiles),
        "Imported",
        Game::new(VERSION),
    )
    .unwrap();
    let events = fixture.lifecycle.events();
    let center = events.download_center();
    let before = center.snapshot().1.len();
    std::thread::scope(|scope| {
        scope.spawn(|| client_request(&server).write_all(b"abc").unwrap());
        fixture.launch(&directory);
    });
    drop(server);
    assert_eq!(fs::read(fixture.client()).unwrap(), b"abc");
    let profile = profile::read(&directory).unwrap().unwrap();
    assert_eq!(profile.game().unwrap().version_id.as_deref(), Some(VERSION));
    assert_eq!(center.snapshot().1.len(), before + 1);
    fixture.launch(&directory);
    assert_eq!(center.snapshot().1.len(), before + 1);
}

#[test]
fn cancelling_an_inflight_download_releases_the_game_lock() {
    let fixture = Fixture::new();
    let server = fixture.serve();
    let request = fixture.request();
    let observed = fixture.observe(&request);
    let events = fixture.lifecycle.events();
    let center = events.download_center();
    let (done, finished) = mpsc::channel();
    let install = std::thread::spawn(move || {
        done.send(request.install_new_workspace("Cancelled instance"))
            .unwrap();
    });
    let _stalled = client_request(&server);
    let (_, tasks) = center.snapshot();
    let task = tasks.iter().find(|task| task.cancellable()).unwrap();
    let task_id = task.id();
    assert!(center.cancel(task_id));
    let error = finished
        .recv_timeout(DEADLINE)
        .expect("cancelling an installation must settle it and release its locks")
        .unwrap_err();
    install.join().unwrap();
    assert_eq!(error, "Installation cancelled.");
    observed.assert_outcome(InstallOutcome::Canceled);
    let (_, tasks) = center.snapshot();
    let task = tasks.iter().find(|task| task.id() == task_id).unwrap();
    assert_eq!(task.state(), TaskState::Cancelled);
    assert!(!task.cancellable());
    assert!(!task.cancelling());
    assert!(task.stages().iter().all(|stage| matches!(
        stage.state(),
        axlauncher_core::desktop::downloads::StageState::Done
            | axlauncher_core::desktop::downloads::StageState::Skipped
            | axlauncher_core::desktop::downloads::StageState::Failed
    )));
    fixture.assert_unpublished();
    assert!(fixture.data.game().lock(GameAccess::Launch).is_ok());
}

const PNG: [u8; 100] = [
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 32, 0, 0, 0, 32, 8, 2,
    0, 0, 0, 252, 24, 237, 163, 0, 0, 0, 43, 73, 68, 65, 84, 120, 156, 99, 224, 18, 145, 163, 41,
    98, 24, 181, 96, 212, 130, 81, 11, 70, 45, 24, 181, 96, 212, 130, 81, 11, 70, 45, 24, 181, 96,
    212, 130, 81, 11, 68, 134, 136, 5, 0, 17, 97, 240, 1, 204, 189, 174, 102, 0, 0, 0, 0, 73, 69,
    78, 68, 174, 66, 96, 130,
];

#[test]
fn a_creation_install_publishes_the_chosen_icon() {
    let fixture = Fixture::new();
    let server = fixture.serve();
    let source = fixture._root.path().join("chosen.png");
    fs::write(&source, PNG).unwrap();
    let request = fixture.request().with_creation_artwork(CreationArtwork {
        icon: Some(source.clone()),
        cover: Some(source),
    });
    let observed = fixture.observe(&request);
    let directory = std::thread::scope(|scope| {
        let install = scope.spawn(move || request.install_new_workspace("Artwork instance"));
        let mut client = client_request(&server);
        client.write_all(b"abc").unwrap();
        install.join().unwrap()
    });
    let directory = directory.expect("install");
    observed.assert_outcome(InstallOutcome::Ready);
    let icon = axlauncher_storage::InstanceArt::Icon.path(&directory);
    let written = fs::read(&icon).unwrap_or_else(|error| panic!("{icon:?}: {error}"));
    assert!(written.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
}
