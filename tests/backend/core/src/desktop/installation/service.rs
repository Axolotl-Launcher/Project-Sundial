// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::desktop::settings::SettingsSnapshot;
use axlauncher_storage::{RunMode, WorkspaceAccess, lock_workspace};

fn install_key(game: &Game) -> Option<String> {
    InstallTarget::for_game(game).map(|target| target.key())
}

#[test]
fn installation_keys_follow_the_profile_not_its_resolved_version() {
    let game = Game::new("1.21.11");
    assert_eq!(install_key(&game).as_deref(), Some("1.21.11"));
    assert_eq!(
        install_key(&game.clone().with_loader(" VANILLA ", None)).as_deref(),
        Some("1.21.11")
    );
    assert_eq!(
        install_key(
            &game
                .clone()
                .with_loader(" FaBrIc ", Some(" 0.18.0 ".into()))
        )
        .as_deref(),
        Some("1.21.11:fabric:0.18.0")
    );
    assert_eq!(
        install_key(&game.clone().with_loader("fabric", Some(" ".into()))).as_deref(),
        Some("1.21.11:fabric")
    );
    assert!(install_key(&game.clone().with_loader("optifine", None)).is_none());
    assert!(install_key(&game.with_loader("unknown", None)).is_none());
}

fn installed_data(root: &Path) -> DataDir {
    DataDir::from_resolved_roots(
        RunMode::Installed,
        root.to_owned(),
        root.join(".axolotl"),
        root.join("cache"),
        root.join("tmp"),
    )
    .unwrap()
}

#[test]
fn stale_installation_cannot_open_the_old_workspace() {
    let root = tempfile::tempdir().unwrap();
    let data = installed_data(root.path());
    axlauncher_state::locations::update_locations(&data, |locations| {
        locations.set_workspace(Some(root.path().join("new workspace")));
        Ok(())
    })
    .unwrap();
    let lifecycle = crate::desktop::events::DesktopLifecycle::start().unwrap();
    let request = InstallRequest::new(
        &data,
        InstallTarget::for_game(&Game::new("1.21.11")).unwrap(),
        SettingsSnapshot::download_options(None),
        &lifecycle.events(),
    )
    .unwrap();
    let result = request.install(data.path(DataPath::Profiles));
    assert!(result.unwrap_err().contains("The workspace has changed"));
    assert!(!data.path(DataPath::Workspace).exists());
}

#[test]
fn an_install_started_after_shutdown_is_cancelled_without_writing() {
    let root = tempfile::tempdir().unwrap();
    let data = installed_data(root.path());
    let mut lifecycle = crate::desktop::events::DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let request = InstallRequest::new(
        &data,
        InstallTarget::for_game(&Game::new("1.21.11")).unwrap(),
        SettingsSnapshot::download_options(None),
        &events,
    )
    .unwrap();
    let shutdown = lifecycle.begin_shutdown().unwrap();
    let result = request.install(data.path(DataPath::Profiles));
    assert_eq!(result.unwrap_err(), "Installation cancelled.");
    shutdown.join().unwrap();
    assert!(!data.path(DataPath::Workspace).exists());
}

#[test]
fn an_installation_excludes_relocation_through_finalization() {
    let root = tempfile::tempdir().unwrap();
    let data = installed_data(root.path());
    let lifecycle = crate::desktop::events::DesktopLifecycle::start().unwrap();
    let request = InstallRequest::new(
        &data,
        InstallTarget::for_game(&Game::new("1.21.11")).unwrap(),
        SettingsSnapshot::download_options(None),
        &lifecycle.events(),
    )
    .unwrap();
    let relocate = || lock_workspace(&data, WorkspaceAccess::Relocate);
    let result = request.run(
        InstallPurpose::Profile,
        |_| {},
        |_| {
            assert!(relocate().is_err());
            Err("fixture stops before the installation starts".into())
        },
        |installed, _| {
            assert!(relocate().is_err());
            installed
        },
    );
    assert_eq!(
        result.unwrap_err(),
        "fixture stops before the installation starts"
    );
    assert!(relocate().is_ok());
}

#[test]
fn an_install_without_system_access_fails_without_writing() {
    use std::sync::mpsc;
    use std::time::Duration;

    use axlauncher_event::{
        CallbackError, CallbackOptions, DispatchOutcome, EventEnvelope, PostHook, Registration,
    };

    struct Terminal(mpsc::Sender<InstallOutcome>);

    impl PostHook<InstallTerminal> for Terminal {
        async fn after(
            &self,
            event: &EventEnvelope<InstallTerminal>,
            _: DispatchOutcome,
        ) -> Result<(), CallbackError> {
            self.0.send(event.payload().outcome()).unwrap();
            Ok(())
        }
    }

    let temp = tempfile::tempdir().unwrap();
    let data = DataDir::isolated(temp.path()).unwrap();
    let target = InstallTarget::for_game(&Game::new("1.21.11")).unwrap();
    let lifecycle = crate::desktop::events::DesktopLifecycle::start().unwrap();
    let events = lifecycle.events();
    let request = InstallRequest::new(
        &data,
        target,
        SettingsSnapshot::download_options(None),
        &events,
    )
    .unwrap();
    let (sent, received) = mpsc::channel();
    let _terminal = events
        .register_event(
            request.terminal_id(),
            Registration::post_hook(
                CallbackOptions::new("install-outcome-test", 0, Duration::from_secs(5)),
                Terminal(sent),
            ),
        )
        .unwrap();
    let error = request.install(temp.path()).unwrap_err();
    assert!(error.contains("installation is not enabled"));
    assert_eq!(
        received.recv_timeout(Duration::from_secs(5)).unwrap(),
        InstallOutcome::Failed
    );
}

#[test]
fn a_loader_is_complete_only_after_its_version_is_recorded() {
    let temporary = tempfile::tempdir().unwrap();
    let directory = profile::create(temporary.path(), "Fixture", Game::new("1.21.11")).unwrap();
    let version = "fabric-loader-example";
    assert_eq!(
        persist_loader_result(&directory, Ok(version.to_owned())).unwrap(),
        version
    );
    assert_eq!(
        profile::read(&directory)
            .unwrap()
            .unwrap()
            .game()
            .unwrap()
            .effective_version(),
        Some(version)
    );
    assert!(persist_loader_result(&directory, Err("installer failed".into())).is_err());
    let saved = profile::read(&directory).unwrap().unwrap();
    assert_eq!(saved.game().unwrap().effective_version(), Some(version));
    assert_eq!(saved.install.status, profile::InstallStatus::Failed);

    let missing = temporary.path().join("removed");
    assert!(persist_loader_result(&missing, Ok(version.to_owned())).is_err());
    assert!(!missing.exists());
}

#[derive(Clone, Default)]
struct InstallDiagnostics(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

impl tracing::Subscriber for InstallDiagnostics {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        let mut fields = self.0.lock().unwrap();
        event.record(
            &mut |field: &tracing::field::Field, value: &dyn std::fmt::Debug| {
                fields.push(format!("{}={value:?}", field.name()));
            },
        );
    }
}

#[test]
fn failed_loader_status_write_reports_only_its_kind_and_preserves_the_install_error() {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("private-path");
    std::fs::write(&directory, b"not a profile directory").unwrap();
    let diagnostics = InstallDiagnostics::default();
    let result = tracing::subscriber::with_default(diagnostics.clone(), || {
        persist_loader_result(&directory, Err("original installer error".into()))
    });
    assert_eq!(result.unwrap_err(), "original installer error");
    let events = diagnostics.0.lock().unwrap().join(" ");
    assert!(
        events.contains("error_kind=\"install_status_write\""),
        "{events}"
    );
    assert!(!events.contains("private-path"));
    assert!(!events.contains("original installer error"));
}

#[test]
fn recording_a_failed_loader_does_not_report_a_status_write_error_on_success() {
    let root = tempfile::tempdir().unwrap();
    let directory = profile::create(root.path(), "Fixture", Game::new("1.21.11")).unwrap();
    let diagnostics = InstallDiagnostics::default();
    let result = tracing::subscriber::with_default(diagnostics.clone(), || {
        persist_loader_result(&directory, Err("installer failed".into()))
    });
    assert_eq!(result.unwrap_err(), "installer failed");
    assert_eq!(
        profile::read(&directory).unwrap().unwrap().install.status,
        profile::InstallStatus::Failed
    );
    assert!(
        !diagnostics
            .0
            .lock()
            .unwrap()
            .join(" ")
            .contains("install_status_write")
    );
}

#[test]
fn rejected_profile_updates_distinguish_invalid_data_from_a_removed_profile() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("private-instance");
    let diagnostics = InstallDiagnostics::default();
    tracing::subscriber::with_default(diagnostics.clone(), || {
        assert!(persist_loader_result(&path, Ok("loader".into())).is_err());
        std::fs::create_dir(&path).unwrap();
        let marker = axlauncher_storage::DirectoryDocument::Profile.path(&path);
        std::fs::write(&marker, b"{").unwrap();
        assert!(persist_loader_result(&path, Ok("loader".into())).is_err());
        assert_eq!(std::fs::read(marker).unwrap(), b"{");
    });
    let events = diagnostics.0.lock().unwrap().join(" ");
    assert!(events.contains("install_profile_missing"), "{events}");
    assert!(events.contains("install_profile_parse"), "{events}");
    assert!(!events.contains("private-instance"));
}

#[tokio::test]
async fn install_diagnostics_record_one_bounded_outcome_per_terminal() {
    use axlauncher_event::{BusConfig, EventBus};
    let bus = EventBus::new(BusConfig::default()).unwrap();
    let events = DesktopEvents::with_bus(bus.clone(), &tokio::runtime::Handle::current());
    for (outcome, expected) in [
        (InstallOutcome::Canceled, "cancelled"),
        (InstallOutcome::Ready, "success"),
        (InstallOutcome::Failed, "failure"),
    ] {
        let diagnostics = InstallDiagnostics::default();
        let _capture = tracing::subscriber::set_default(diagnostics.clone());
        let attempt = Observation::new(
            &events,
            EventScope::Installation(Uuid::new_v4()),
            events.try_reserve(EventScope::System).unwrap(),
            InstallPurpose::Profile,
            None,
            false,
        );
        attempt.finish(outcome, None, Some("private reason".into()));
        let fields = diagnostics.0.lock().unwrap().join(" ");
        assert_eq!(fields.matches("operation finished").count(), 1, "{fields}");
        assert!(
            fields.contains(&format!("outcome=\"{expected}\"")),
            "{fields}"
        );
        assert!(!fields.contains("private reason"));
    }
    bus.shutdown().await;
}

#[test]
fn creation_artwork_lists_only_chosen_images() {
    let artwork = CreationArtwork {
        icon: Some(std::path::PathBuf::from("icon.png")),
        cover: None,
    };

    let entries: Vec<_> = artwork.entries().collect();

    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].0, axlauncher_storage::InstanceArt::Icon);
    assert!(!artwork.is_empty());
    assert!(CreationArtwork::default().is_empty());
    assert_eq!(CreationArtwork::default().entries().count(), 0);
}
