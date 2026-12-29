// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_install::{loader, vanilla};
use axlauncher_launch::Target;
use axlauncher_spi::game::StopSignal;
use axlauncher_storage::GameAccess;
use axlauncher_worker::Cancellation;
use std::fs::File;
use std::sync::{Arc, Mutex, atomic::Ordering};

use crate::desktop::{
    installation::{InstallRequest, InstallTarget},
    instance_model::Instance,
    settings::DownloadOptions,
};

use super::{
    DesktopEvents, LaunchFailure, LaunchFailureKind, LaunchJob, LaunchState, observe::Observation,
};

/// Controls installation cancellation before spawn and stopping after spawn.
#[derive(Clone, Default)]
pub struct LaunchControl {
    stop: StopSignal,
    installation: Arc<Mutex<Cancellation>>,
}

impl LaunchControl {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
        self.installation
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .cancel();
    }

    pub fn is_requested(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    pub(super) fn stop_signal(&self) -> StopSignal {
        self.stop.clone()
    }

    fn begin_installation(&self) -> Result<Cancellation, LaunchFailure> {
        let mut current = self
            .installation
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.is_requested() {
            return Err(LaunchFailure::Canceled);
        }
        *current = Cancellation::default();
        Ok(current.clone())
    }
}

impl LaunchJob {
    pub(super) fn game_tree(&self) -> &axlauncher_storage::GameDir {
        self.instance.location().tree()
    }

    fn install_request(
        &self,
        options: DownloadOptions,
        events: &super::DesktopEvents,
    ) -> Result<Option<(InstallRequest, Instance)>, LaunchFailure> {
        let Some(target) = InstallTarget::for_instance(&self.instance) else {
            return Ok(None);
        };
        let request = InstallRequest::new(&self.data, target, options, events)
            .map_err(LaunchFailure::Admission)?;
        Ok(Some((request, self.instance.clone())))
    }

    fn apply_installed_version(&mut self, version: String) {
        self.request.version_id = version;
        self.unresolved_version = false;
    }

    fn runtime_request(
        &self,
        options: DownloadOptions,
        events: &super::DesktopEvents,
    ) -> Result<InstallRequest, LaunchFailure> {
        let target = InstallTarget::for_runtime(self.version_id());
        InstallRequest::new(&self.data, target, options, events)
            .map(|request| request.with_instance(Some(self.instance.id())))
            .map_err(LaunchFailure::Admission)
    }

    pub(super) fn lock_game_for_launch(&self) -> Result<File, LaunchFailure> {
        self.request
            .game_root
            .lock(GameAccess::Launch)
            .map_err(|error| {
                LaunchFailure::Failed(format!("Cannot lock shared game files for launch: {error}"))
            })
    }

    pub(super) fn check_files(&self) -> Result<(), LaunchFailure> {
        if self.unresolved_version {
            return Err(LaunchFailure::NeedsInstall(
                "The instance loader has not been installed.".into(),
            ));
        }
        let game = &self.request.game_root;
        let version = self.version_id();
        let target = Target::host();
        let checked = if self.vanilla {
            vanilla::check_instance_files(game, self.instance_directory(), version, &target)
        } else {
            loader::check_instance_files(game, self.instance_directory(), version, &target)
        };
        checked
            .and_then(|()| match &self.processors {
                Some(processors) => processors.verify(game, version),
                None => Ok(()),
            })
            .map_err(LaunchFailure::NeedsInstall)
    }
}

/// Preserve the installer error for the caller, and the missing prerequisite
/// for the launch guide. Cancellation and admission errors keep their own kind.
pub(super) enum PreparationFailure {
    Launch(LaunchFailure),
    Install(LaunchFailureKind, String),
}

impl From<LaunchFailure> for PreparationFailure {
    fn from(failure: LaunchFailure) -> Self {
        Self::Launch(failure)
    }
}

pub(super) struct Preparation<'a> {
    pub job: &'a mut LaunchJob,
    pub control: &'a LaunchControl,
    pub events: &'a DesktopEvents,
    pub observation: &'a mut Observation,
}

impl Preparation<'_> {
    pub(super) async fn ensure_installed(
        &mut self,
        options: DownloadOptions,
    ) -> Result<File, PreparationFailure> {
        let lock = self.ensure_game_files(options.clone()).await?;
        self.ensure_java(options).await?;
        Ok(lock)
    }

    async fn ensure_game_files(
        &mut self,
        options: DownloadOptions,
    ) -> Result<File, PreparationFailure> {
        let lock = self.job.lock_game_for_launch()?;
        let Err(missing) = self.job.check_files() else {
            return Ok(lock);
        };
        drop(lock);
        let cancellation = self.control.begin_installation()?;
        let Some((request, instance)) = self.job.install_request(options, self.events)? else {
            return Err(missing.into());
        };
        let request = request.with_cancellation(cancellation.clone());
        self.observation.advance(LaunchState::Installing);
        let installed = tokio::task::spawn_blocking(move || install(request, &instance))
            .await
            .map_err(|error| LaunchFailure::Failed(error.to_string()))?;
        if cancellation.is_cancelled() || (self.control.is_requested() && installed.is_err()) {
            return Err(LaunchFailure::Canceled.into());
        }
        if let Some(version) = installed.map_err(|reason| {
            PreparationFailure::Install(LaunchFailureKind::NeedsInstall, reason)
        })? {
            self.observation.record_installed_version(&version);
            self.job.apply_installed_version(version);
        }
        let lock = self.job.lock_game_for_launch()?;
        self.job.check_files()?;
        Ok(lock)
    }

    async fn ensure_java(&mut self, options: DownloadOptions) -> Result<(), PreparationFailure> {
        if self.control.is_requested() {
            return Err(LaunchFailure::Canceled.into());
        }
        let inspection = self.job.inspect().map_err(super::launch_error)?;
        let Some(required) = inspection
            .version()
            .java_version
            .as_ref()
            .map(|java| java.major)
        else {
            return Ok(());
        };
        if inspection.java().is_some() {
            return Ok(());
        }
        let cancellation = self.control.begin_installation()?;
        let request = self
            .job
            .runtime_request(options, self.events)?
            .with_cancellation(cancellation.clone());
        self.observation.advance(LaunchState::Installing);
        let result = tokio::task::spawn_blocking(move || request.provision_java(required))
            .await
            .map_err(|error| LaunchFailure::Failed(error.to_string()))?;
        if self.control.is_requested() || cancellation.is_cancelled() {
            return Err(LaunchFailure::Canceled.into());
        }
        result.map_err(|reason| {
            PreparationFailure::Install(LaunchFailureKind::JavaRequired(required), reason)
        })
    }
}

fn install(request: InstallRequest, instance: &Instance) -> Result<Option<String>, String> {
    if instance.profile_id().is_some() {
        request.install_profile(instance).map(Some)
    } else {
        request.repair_minecraft(instance, drop).map(|()| None)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/launching/installation_control.rs"]
mod tests;
