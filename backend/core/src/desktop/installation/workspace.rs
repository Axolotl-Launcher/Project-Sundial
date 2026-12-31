// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::PathBuf;

use axlauncher_state::profile::{Game, Profile, StagedProfile};
use axlauncher_storage::DataDir;

use crate::desktop::downloads::StageKind;
use crate::desktop::events::DesktopEvents;
use crate::desktop::instances::{
    CommitSelection, DesktopInstances, InstanceChange, InstanceCreation,
};
use crate::desktop::settings::DownloadOptions;

use super::{
    CreationArtwork, DataPath, InstallPurpose, InstallRequest, Instance, InstanceId, TaskStages,
    begin_publish, optifabric, record_profile_failure,
};

struct PendingOptiFabric {
    file: optifabric::OptiFabricFile,
    mods: PathBuf,
}

struct NewWorkspace {
    profile: Profile,
    instance: Option<InstanceId>,
    data: DataDir,
    stage: StagedProfile,
    instances: DesktopInstances,
    pending: Option<PendingOptiFabric>,
    artwork: CreationArtwork,
    options: DownloadOptions,
    events: DesktopEvents,
}

impl InstallRequest {
    // no-trace: InstallRequest::run owns the install span and record_profile_failure classifies persistence errors.
    pub fn install_profile(self, instance: &Instance) -> Result<String, String> {
        let profile = instance.profile().ok_or("Expected a workspace profile.")?;
        let directory = instance.location().directory();
        let data = self.data.clone();
        let instances = DesktopInstances::new(data.clone(), &self.events);
        self.with_instance(Some(instance.id()))
            .with_mods_directory(directory.join("mods"))
            .run(InstallPurpose::Profile, drop, Ok, |installed, stages| {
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
            })
    }

    pub fn install_new_workspace(self, name: &str) -> Result<PathBuf, String> {
        if !axlauncher_domain::is_visible_instance_name(name.trim()) {
            return self.reject_new_instance("Instance name must be visible text.".into());
        }
        let optifabric = match self.resolve_optifabric() {
            Ok(file) => file,
            Err(error) => return self.reject_new_instance(error),
        };
        let profile = Profile::new(name.trim(), Some(self.profile_game(&optifabric)));
        let instance = InstanceId::from_profile(profile.id());
        let data = self.data.clone();
        let instances = DesktopInstances::new(data.clone(), &self.events);
        let stage =
            StagedProfile::new(data.path(DataPath::Profiles)).map_err(|error| error.to_string())?;
        let mods = stage.directory().join("mods");
        let workspace = NewWorkspace {
            profile,
            instance,
            data,
            stage,
            instances,
            pending: optifabric.map(|file| PendingOptiFabric {
                file,
                mods: mods.clone(),
            }),
            artwork: self.artwork.clone(),
            options: self.options.clone(),
            events: self.events.clone(),
        };
        self.with_instance(instance).with_mods_directory(mods).run(
            InstallPurpose::NewInstance,
            drop,
            Ok,
            |installed, stages| workspace.publish(installed, stages),
        )
    }

    fn profile_game(&self, optifabric: &Option<optifabric::OptiFabricFile>) -> Game {
        let mut game = Game::new(self.target.0.game_version());
        if let Some((loader, build)) = self.target.0.loader() {
            game = game.with_loader(loader.as_str(), build.map(str::to_owned));
        }
        for adjunct in self.target.0.adjuncts() {
            game = game.with_adjunct(adjunct.kind.as_str(), adjunct.version.clone());
        }
        match optifabric {
            Some(file) => game.with_adjunct(optifabric::kind_name(), Some(file.id.to_string())),
            None => game,
        }
    }

    fn resolve_optifabric(&self) -> Result<Option<optifabric::OptiFabricFile>, String> {
        if !optifabric::needed(&self.target.0) {
            return Ok(None);
        }
        let game_version = self.target.0.game_version().to_owned();
        let resolved = self
            .events
            .runtime()
            .drive_owner_work(optifabric::resolve(&game_version));
        resolved?.map_or_else(
            || {
                Err(format!(
                    "OptiFine requires OptiFabric, and no OptiFabric version supports Minecraft {game_version}."
                ))
            },
            |file| Ok(Some(file)),
        )
    }
}

impl NewWorkspace {
    fn write_artwork(&self) -> Result<(), String> {
        let directory = self.stage.directory();
        for (kind, source) in self.artwork.entries() {
            write_art(kind, source, directory)?;
        }
        Ok(())
    }

    fn publish(
        self,
        installed: Result<String, String>,
        stages: &TaskStages,
    ) -> Result<PathBuf, String> {
        let version = installed?;
        axlauncher_install::prepare::prepare_instance_assets(
            self.data.game(),
            self.stage.directory(),
            &version,
        )?;
        if let Some(pending) = &self.pending {
            download_optifabric(pending, stages, &self.options, &self.events)?;
        }
        self.write_artwork()?;
        let commit = self
            .instances
            .begin_change(CommitSelection::MayChange)
            .map_err(|error| error.to_string())?;
        begin_publish(stages)?;
        let directory = self
            .stage
            .publish_installed(self.profile, &version, None)
            .map_err(|error| error.to_string())?;
        commit.publish(
            self.instance,
            InstanceChange::Created(InstanceCreation::New),
        );
        Ok(directory)
    }
}

fn write_art(
    kind: axlauncher_storage::InstanceArt,
    source: &std::path::Path,
    directory: &std::path::Path,
) -> Result<(), String> {
    crate::desktop::instance_queries::write_creation(kind, source, directory).map_err(|error| {
        format!(
            "Cannot use the chosen {} image: {error}",
            artwork_name(kind)
        )
    })
}

fn artwork_name(kind: axlauncher_storage::InstanceArt) -> &'static str {
    match kind {
        axlauncher_storage::InstanceArt::Icon => "icon",
        axlauncher_storage::InstanceArt::Cover => "cover",
    }
}

fn download_optifabric(
    pending: &PendingOptiFabric,
    stages: &TaskStages,
    options: &DownloadOptions,
    events: &DesktopEvents,
) -> Result<(), String> {
    let stage = stages.stage(StageKind::LoaderInstaller);
    stage.start();
    let downloaded = events.runtime().drive_owner_work(async {
        let downloader = stage.downloader(options);
        optifabric::install(&downloader, &pending.file, &pending.mods).await
    });
    match downloaded {
        Ok(()) => {
            stage.done();
            Ok(())
        }
        Err(error) => {
            stage.fail();
            Err(error)
        }
    }
}
