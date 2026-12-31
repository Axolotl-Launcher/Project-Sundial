// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fs::File;
use std::path::{Path, PathBuf};

use axlauncher_event::{EventId, EventScope, Reservation, ReserveError};
pub use axlauncher_install::prepare::Progress;
use axlauncher_install_runtime::session;
use axlauncher_observability::record_error;
use axlauncher_spi::LoaderKind;
use axlauncher_state::profile::{self, Game};
use axlauncher_storage::{DataDir, DataPath, InstanceArt};
use uuid::Uuid;

use super::{
    events::{DesktopEvents, ShutdownHook},
    instance_model::{Instance, InstanceId},
    java,
    settings::DownloadOptions,
    workspace_relocation::lock_active_workspace,
};

pub use super::downloads::InstallPurpose;
pub(super) use axlauncher_worker::Cancellation as InstallCancellation;

mod minecraft;
mod observe;
pub(in crate::desktop) mod optifabric;
mod preparation;
mod stages;
mod upgrade;
mod workspace;

use super::downloads::{DownloadTaskKind, StageKind, TaskOutcome, TaskOwner, TaskStages};
pub(super) use stages::GAME_STAGES;
use stages::InstallStages;

pub use minecraft::StagedMinecraftPack;
use observe::Observation;
pub use observe::{InstallEvent, InstallOutcome, InstallRetry, InstallState, InstallTerminal};
pub(in crate::desktop) use preparation::{Preparation, prepare_shared};
pub use upgrade::{
    DesktopInstanceUpgrade, InstanceUpgradeMode, InstanceUpgradePlan, InstanceUpgradeProgress,
};

#[derive(Clone, Debug, Default)]
pub struct CreationArtwork {
    pub icon: Option<PathBuf>,
    pub cover: Option<PathBuf>,
}

impl CreationArtwork {
    pub(in crate::desktop) fn is_empty(&self) -> bool {
        self.icon.is_none() && self.cover.is_none()
    }

    pub(in crate::desktop) fn entries(&self) -> impl Iterator<Item = (InstanceArt, &Path)> {
        [
            (InstanceArt::Icon, self.icon.as_deref()),
            (InstanceArt::Cover, self.cover.as_deref()),
        ]
        .into_iter()
        .filter_map(|(kind, source)| source.map(|source| (kind, source)))
    }
}

pub struct InstallTarget(session::Target, Option<String>);

impl InstallTarget {
    pub(in crate::desktop) fn for_runtime(version: &str) -> Self {
        Self(session::Target::new(version.to_owned(), None), None)
    }

    pub fn for_creation(game: &super::data::GameSelection) -> Option<Self> {
        Self::build(&game.0, true)
    }

    pub fn for_profile(instance: &Instance) -> Option<Self> {
        instance.profile()?.map_game(Self::for_game).flatten()
    }

    pub fn for_instance(instance: &Instance) -> Option<Self> {
        if let Some(profile) = instance.profile() {
            return profile.map_game(Self::for_game).flatten();
        }
        let game = instance.game()?;
        let base = game.base().or_else(|| game.version())?;
        let loader = game.loader().and_then(|loader| {
            let kind = LoaderKind::parse(loader.kind())?;
            let build = loader.build()?.to_owned();
            (game.base().is_some() && matches!(kind, LoaderKind::Forge | LoaderKind::NeoForge))
                .then_some((kind, Some(build)))
        });
        Some(Self(
            session::Target::new(base.to_owned(), loader),
            Some(instance.name().to_owned()),
        ))
    }

    pub fn key(&self) -> String {
        if let Some(folder) = &self.1 {
            return format!("minecraft-instance:{folder}");
        }
        let minecraft = self.0.game_version();
        let Some((kind, build)) = self.0.loader() else {
            return minecraft.to_owned();
        };
        let key = format!("{minecraft}:{kind}");
        match build {
            Some(version) => format!("{key}:{version}"),
            None => key,
        }
    }

    pub fn is_loader(&self) -> bool {
        self.0.loader().is_some()
    }
}

pub struct InstallRequest {
    data: DataDir,
    target: InstallTarget,
    options: DownloadOptions,
    events: DesktopEvents,
    terminal: Option<Reservation>,
    task: Option<TaskStages>,
    scope: EventScope,
    instance: Option<InstanceId>,
    mods: Option<PathBuf>,
    artwork: CreationArtwork,
    cancellation: InstallCancellation,
    _shutdown: ShutdownHook,
}

impl InstallRequest {
    pub fn for_root(
        data: &crate::desktop::data::DataRoot,
        target: InstallTarget,
        options: DownloadOptions,
        events: &DesktopEvents,
    ) -> Result<Self, ReserveError> {
        Self::new(&data.0, target, options, events)
    }

    // no-trace: reserves install request identity and a shutdown hook; install work traces itself.
    pub fn new(
        data: &DataDir,
        target: InstallTarget,
        options: DownloadOptions,
        events: &DesktopEvents,
    ) -> Result<Self, ReserveError> {
        let scope = EventScope::Installation(Uuid::new_v4());
        let cancellation = InstallCancellation::default();
        let shutdown = events.register_shutdown({
            let cancellation = cancellation.clone();
            move || cancellation.cancel()
        });
        Ok(Self {
            data: data.clone(),
            target,
            options,
            events: events.clone(),
            terminal: Some(events.try_reserve(EventScope::System)?),
            task: None,
            scope,
            instance: None,
            mods: None,
            artwork: CreationArtwork::default(),
            cancellation,
            _shutdown: shutdown,
        })
    }

    pub(in crate::desktop) fn with_cancellation(
        mut self,
        cancellation: InstallCancellation,
    ) -> Self {
        self._shutdown = self.events.register_shutdown({
            let cancellation = cancellation.clone();
            move || cancellation.cancel()
        });
        self.cancellation = cancellation;
        self
    }

    pub(super) fn shutdown(&self) {
        self.cancellation.cancel();
    }

    fn with_task(mut self, task: TaskStages) -> Self {
        self.task = Some(task);
        self
    }

    pub fn scope(&self) -> EventScope {
        self.scope
    }

    pub fn terminal_id(&self) -> EventId {
        self.terminal
            .as_ref()
            .expect("install terminal reservation")
            .id()
    }

    pub fn with_instance(mut self, instance: Option<InstanceId>) -> Self {
        self.instance = instance;
        self
    }

    pub(in crate::desktop) fn with_mods_directory(mut self, mods: PathBuf) -> Self {
        self.mods = Some(mods);
        self
    }

    pub fn with_creation_artwork(mut self, artwork: CreationArtwork) -> Self {
        self.artwork = artwork;
        self
    }

    pub fn install(self, directory: &Path) -> Result<Option<String>, String> {
        if self.events.services_shutdown().is_cancelled() {
            self.shutdown();
        }
        let is_loader = self.target.is_loader();
        self.run(
            InstallPurpose::Profile,
            |_| {},
            Ok,
            |installed, stages| {
                let installed =
                    installed.and_then(|version| begin_publish(stages).map(|()| version));
                finish_profile(directory, is_loader, installed)
            },
        )
    }

    pub fn prepare(self, report: impl FnMut(Progress)) -> Result<String, String> {
        self.run(
            InstallPurpose::GamePreparation,
            report,
            Ok,
            |installed, _| installed,
        )
    }

    pub(in crate::desktop) fn provision_java(self, major: u32) -> Result<(), String> {
        self.run(
            InstallPurpose::JavaRuntime,
            drop,
            |command| Ok(command.with_required_java(major)),
            |result, stages| result.and_then(|_| finish_without_publish(stages)),
        )
    }

    fn run<T>(
        mut self,
        purpose: InstallPurpose,
        mut report: impl FnMut(Progress),
        configure: impl FnOnce(session::Command) -> Result<session::Command, String>,
        finish: impl FnOnce(Result<String, String>, &TaskStages) -> Result<T, String>,
    ) -> Result<T, String> {
        let terminal = self
            .terminal
            .take()
            .ok_or("No reserved install terminal is available.")?;
        let mut observation = Observation::new(
            &self.events,
            self.scope,
            terminal,
            purpose,
            self.instance,
            false,
        );
        let _span = observation.enter();
        if self.cancellation.is_cancelled() {
            let error = "Installation cancelled.".to_owned();
            observation.finish(InstallOutcome::Canceled, None, Some(error.clone()));
            return Err(error);
        }
        let task = self.task.take();
        let (workspace, stages, owner) = match self.admit(task, purpose) {
            Ok(admitted) => admitted,
            Err(error) => {
                observation.finish(InstallOutcome::Failed, None, Some(error.clone()));
                return Err(error);
            }
        };
        observation.started();
        let tracking = InstallStages::new(stages.clone());
        let installed = self.run_session(
            workspace.as_ref(),
            configure,
            &stages,
            &tracking,
            &mut observation,
            &mut report,
        );
        let installed = if stages.cancellation().is_cancelled() || observation.was_cancelled() {
            Err("Installation cancelled.".into())
        } else {
            installed
        };
        match &installed {
            Ok(_) => tracking.done(),
            Err(_) if !stages.cancellation().is_cancelled() => tracking.fail(),
            Err(_) => (),
        }
        finish_install(purpose, installed, finish, stages, owner, observation)
    }

    fn admit(
        &self,
        task: Option<TaskStages>,
        purpose: InstallPurpose,
    ) -> Result<(Option<File>, TaskStages, Option<TaskOwner>), String> {
        let workspace = lock_active_workspace(&self.data)?;
        let (stages, owner) = match task {
            Some(stages) => (stages, None),
            None => {
                let owner = self.begin_task(purpose)?;
                (owner.stages(), Some(owner))
            }
        };
        Ok((workspace, stages, owner))
    }
    fn begin_task(&self, purpose: InstallPurpose) -> Result<TaskOwner, String> {
        let mut planned = if purpose == InstallPurpose::JavaRuntime {
            vec![StageKind::JavaRuntime]
        } else {
            GAME_STAGES.to_vec()
        };
        if matches!(
            purpose,
            InstallPurpose::Profile | InstallPurpose::NewInstance
        ) {
            planned.push(StageKind::Publish);
        }
        self.events
            .download_center()
            .begin_cancellable(
                DownloadTaskKind::Install { purpose },
                &self.target.key(),
                &planned,
                self.cancellation.clone(),
            )
            .map_err(|error| error.to_string())
    }

    fn run_session(
        &self,
        workspace: Option<&File>,
        configure: impl FnOnce(session::Command) -> Result<session::Command, String>,
        stages: &TaskStages,
        tracking: &InstallStages,
        observation: &mut Observation<'_>,
        report: &mut impl FnMut(Progress),
    ) -> Result<String, String> {
        let cancellation = stages.cancellation();
        if cancellation.is_cancelled() {
            return Err("Installation cancelled.".into());
        }
        let command = configure(session::Command::new(
            self.target.0.clone(),
            self.options.network(&self.events.session_drivers())?,
            axlauncher_download_spi::DEFAULT_CONCURRENCY,
            java::install_snapshot(&self.data),
        ))?
        .with_workspace_lock(workspace)?;
        let command = match &self.mods {
            Some(mods) => command.with_mods_directory(mods.clone()),
            None => command,
        };
        crate::desktop::system_access::check_install()?;
        self.events.runtime().drive_owner_work(session::install(
            &self.data,
            command,
            || Ok(stages.stage(tracking.active()?).downloader(&self.options)),
            cancellation,
            |path, major| java::register_provisioned(&self.data, &path, major),
            |update| {
                tracking.update(&update);
                observation.update(update, report);
            },
        ))
    }
}

fn finish_without_publish(stages: &TaskStages) -> Result<(), String> {
    if stages.begin_commit() {
        Ok(())
    } else {
        Err("Installation cancelled.".into())
    }
}

fn begin_publish(stages: &TaskStages) -> Result<(), String> {
    if !stages.begin_commit() {
        return Err("Installation cancelled.".into());
    }
    stages.stage(StageKind::Publish).start();
    Ok(())
}

fn finish_install<T>(
    purpose: InstallPurpose,
    installed: Result<String, String>,
    finish: impl FnOnce(Result<String, String>, &TaskStages) -> Result<T, String>,
    stages: TaskStages,
    owner: Option<TaskOwner>,
    observation: Observation<'_>,
) -> Result<T, String> {
    let resolved = match purpose {
        InstallPurpose::NewInstance | InstallPurpose::Repair | InstallPurpose::JavaRuntime => None,
        _ => installed.as_ref().ok().cloned(),
    };
    let result = finish(installed, &stages);
    let (outcome, task) = if result.is_ok() {
        (InstallOutcome::Ready, TaskOutcome::Completed)
    } else if stages.cancellation().is_cancelled() || observation.was_cancelled() {
        (InstallOutcome::Canceled, TaskOutcome::Cancelled)
    } else {
        (InstallOutcome::Failed, TaskOutcome::Failed)
    };
    let reason = result.as_ref().err().cloned();
    observation.finish(outcome, resolved, reason);
    if let Some(owner) = owner {
        owner.finish(task);
    }
    result
}

fn finish_profile(
    directory: &Path,
    is_loader: bool,
    installed: Result<String, String>,
) -> Result<Option<String>, String> {
    if is_loader {
        return persist_loader_result(directory, installed).map(Some);
    }
    installed.map(|_| None)
}

fn record_profile_failure(error: &profile::ProfileUpdateError) {
    use profile::{DiscoveryError as Discovery, ProfileUpdateError as Update};

    let kind = match error {
        Update::Read(Discovery::Parse { .. }) => "install_profile_parse",
        Update::Read(Discovery::UnsupportedSchema { .. }) => "install_profile_schema",
        Update::Read(Discovery::InvalidManifest { .. }) => "install_profile_invalid",
        Update::Read(Discovery::Read { .. }) => "install_profile_read",
        Update::Write(_) => "install_profile_write",
        Update::MissingProfile(_) => "install_profile_missing",
        Update::MissingGame(_) => "install_game_missing",
        Update::ChangedProfile(_) | Update::ChangedField(_) => "install_profile_changed",
        Update::PackLockCleanup { .. } => "install_pack_cleanup",
        Update::Cancelled => return,
    };
    record_error(&tracing::Span::current(), kind);
}

fn persist_loader_result(
    directory: &Path,
    installed: Result<String, String>,
) -> Result<String, String> {
    let recorded = installed.and_then(|version| {
        profile::mark_installed(directory, &version)
            .inspect_err(record_profile_failure)
            .map_err(|error| error.to_string())?;
        Ok(version)
    });
    if recorded.is_err()
        && let Err(error) = profile::mark_failed(directory)
    {
        let kind = match error {
            profile::ProfileUpdateError::MissingProfile(_) => "install_status_missing_profile",
            profile::ProfileUpdateError::Read(_) => "install_status_read",
            _ => "install_status_write",
        };
        record_error(&tracing::Span::current(), kind);
    }
    recorded
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/installation/service.rs"]
mod tests;
