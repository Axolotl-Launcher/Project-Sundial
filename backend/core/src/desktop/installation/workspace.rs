// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::PathBuf;

use axlauncher_state::profile::{Game, Profile, StagedProfile};

use crate::desktop::downloads::StageKind;
use crate::desktop::instances::{
    CommitSelection, DesktopInstances, InstanceChange, InstanceCreation,
};

use super::{
    DataPath, InstallPurpose, InstallRequest, Instance, InstanceId, begin_publish, optifabric,
    record_profile_failure,
};

struct PendingOptiFabric {
    file: optifabric::OptiFabricFile,
    mods: PathBuf,
}

impl InstallRequest {
    // no-trace: InstallRequest::run owns the install span and record_profile_failure classifies persistence errors.
    pub fn install_profile(self, instance: &Instance) -> Result<String, String> {
        let profile = instance.profile().ok_or("Expected a workspace profile.")?;
        let directory = instance.location().directory();
        let data = self.data.clone();
        let instances = DesktopInstances::new(data.clone(), &self.events);
        self.with_instance(Some(instance.id())).run(
            InstallPurpose::Profile,
            drop,
            Ok,
            |installed, stages| {
                let version = installed?;
                let commit = instances
                    .begin_change(CommitSelection::Preserve)
                    .map_err(|error| error.to_string())?;
                begin_publish(stages)?;
                axlauncher_install::prepare::prepare_instance_assets(
                    data.game(),
                    directory,
                    &version,
                )?;
                axlauncher_state::profile::mark_installed_if_current(directory, profile, &version)
                    .inspect_err(record_profile_failure)
                    .map_err(|error| error.to_string())?;
                commit.publish(Some(instance.id()), InstanceChange::Installed);
                Ok(version)
            },
        )
    }

    pub fn install_new_workspace(self, name: &str) -> Result<PathBuf, String> {
        if !axlauncher_domain::is_visible_instance_name(name.trim()) {
            return self.reject_new_instance("Instance name must be visible text.".into());
        }
        let game_version = self.target.0.game_version().to_owned();
        let pending = match optifabric::needed(&self.target.0) {
            false => None,
            true => match self
                .events
                .runtime()
                .drive_owner_work(optifabric::resolve(&game_version))
            {
                Ok(Some(file)) => Some(file),
                Ok(None) => {
                    return self.reject_new_instance(format!(
                        "OptiFine requires OptiFabric, and no OptiFabric version supports Minecraft {game_version}."
                    ));
                }
                Err(error) => return self.reject_new_instance(error),
            },
        };
        let mut game = Game::new(&game_version);
        if let Some((loader, build)) = self.target.0.loader() {
            game = game.with_loader(loader.as_str(), build.map(str::to_owned));
        }
        for adjunct in self.target.0.adjuncts() {
            game = game.with_adjunct(adjunct.kind.as_str(), adjunct.version.clone());
        }
        if let Some(file) = &pending {
            game = game.with_adjunct(optifabric::kind_name(), Some(file.id.to_string()));
        }
        let profile = Profile::new(name.trim(), Some(game));
        let instance = InstanceId::from_profile(profile.id());
        let data = self.data.clone();
        let options = self.options.clone();
        let events = self.events.clone();
        let instances = DesktopInstances::new(data.clone(), &self.events);
        let stage = StagedProfile::new(data.path(DataPath::Profiles))
            .map_err(|error| error.to_string())?;
        let mods = stage.directory().join("mods");
        let pending = pending.map(|file| PendingOptiFabric {
            file,
            mods: mods.clone(),
        });
        self.with_instance(instance).run(
            InstallPurpose::NewInstance,
            drop,
            |command| Ok(command.with_mods_directory(mods)),
            |installed, stages| {
                let version = installed?;
                axlauncher_install::prepare::prepare_instance_assets(
                    data.game(),
                    stage.directory(),
                    &version,
                )?;
                if let Some(pending) = &pending {
                    let stage_handle = stages.stage(StageKind::LoaderInstaller);
                    stage_handle.start();
                    let downloaded = events.runtime().drive_owner_work(async {
                        let downloader = stage_handle.downloader(&options);
                        optifabric::install(&downloader, &pending.file, &pending.mods).await
                    });
                    match downloaded {
                        Ok(()) => stage_handle.done(),
                        Err(error) => {
                            stage_handle.fail();
                            return Err(error);
                        }
                    }
                }
                let commit = instances
                    .begin_change(CommitSelection::MayChange)
                    .map_err(|error| error.to_string())?;
                begin_publish(stages)?;
                let directory = stage
                    .publish_installed(profile, &version, None)
                    .map_err(|error| error.to_string())?;
                commit.publish(instance, InstanceChange::Created(InstanceCreation::New));
                Ok(directory)
            },
        )
    }
}
