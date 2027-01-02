// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{path::PathBuf, time::Instant};

use axlauncher_domain::{is_version_id, is_visible_instance_name};
use axlauncher_instance_content::operations::override_upgrade_blocker;
use axlauncher_minecraft_instances::NativeUpgradeSource;
use axlauncher_state::profile::{Game, InstanceUpgradeSnapshot, Profile, StagedProfile};
use axlauncher_storage::{DataDir, DataPath, ManagedFile};

use crate::desktop::{
    content::{
        ContentClient, ContentInstance, DesktopContent, InstanceUpgradeMod,
        instance_upgrade::verify_upgrade_mods, transfers::apply_upgrade_mods,
    },
    data::{DataRoot, GameSelection, profile_game},
    downloads::{DownloadTaskKind, StageKind, TaskOutcome, TaskStages},
    events::DesktopEvents,
    instance_model::{Instance, InstanceId},
    instances::{CommitSelection, DesktopInstances, InstanceChange, InstanceCreation},
    loader_support,
    settings::DownloadOptions,
};

use super::{InstallRequest, InstallTarget};

#[derive(Clone)]
pub struct InstanceUpgradePlan {
    source: ContentInstance,
    expected: UpgradeSource,
    target: Game,
    mods: Vec<InstanceUpgradeMod>,
    catalog_incomplete: bool,
}

#[derive(Clone)]
enum UpgradeSource {
    Workspace(Box<Profile>),
    Minecraft(Box<NativeUpgradeSource>),
}

impl UpgradeSource {
    fn capture(content: &DesktopContent, source: &ContentInstance) -> Result<Self, String> {
        if let Some(location) = source.minecraft_location() {
            return Ok(Self::Minecraft(Box::new(
                location.upgrade_source().map_err(message)?,
            )));
        }
        let profile = content.upgrade_source_profile(source).map_err(message)?;
        if profile.is_linked() {
            return Err("Unlink the modpack before changing the Minecraft version.".into());
        }
        Ok(Self::Workspace(Box::new(profile)))
    }

    fn game(&self) -> Option<Game> {
        match self {
            Self::Workspace(profile) => profile.map_game(Clone::clone),
            Self::Minecraft(source) => profile_game(source.minecraft(), source.loader()),
        }
    }
}

impl InstanceUpgradePlan {
    pub fn supports_in_place(&self) -> bool {
        matches!(self.expected, UpgradeSource::Workspace(_))
    }

    pub fn mods(&self) -> &[InstanceUpgradeMod] {
        &self.mods
    }

    pub fn catalog_incomplete(&self) -> bool {
        self.catalog_incomplete
    }

    pub fn set_keep_unverified(&mut self, path: &str, keep: bool) {
        let started = Instant::now();
        if override_upgrade_blocker(&mut self.mods, path, keep) {
            tracing::debug!(
                mods = self.mods.len(),
                duration_ms = started.elapsed().as_secs_f64() * 1000.0,
                "upgrade blockers recomputed"
            );
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceUpgradeProgress {
    Copying,
    PreparingMods,
    InstallingGame,
    Publishing,
}

pub enum InstanceUpgradeMode {
    Copy,
    InPlace { backup_name: String },
}

#[derive(Clone)]
pub struct DesktopInstanceUpgrade {
    data: DataDir,
    events: DesktopEvents,
    content: DesktopContent,
}

impl DesktopInstanceUpgrade {
    pub fn new(data: DataRoot, events: &DesktopEvents) -> Self {
        let content = ContentClient::new(events).bind(data.clone());
        Self {
            data: data.0,
            events: events.clone(),
            content,
        }
    }

    pub fn source_game(instance: &Instance) -> Option<GameSelection> {
        if let Some(game) = instance.native_game() {
            return profile_game(game.minecraft(), game.loader()).map(Into::into);
        }
        let game = instance.profile()?.map_game(|game| game)?;
        (!game.is_runtime_isolated()).then(|| game.clone().into())
    }

    // no-trace: reports its timing to the upgrade flow that traces the operation
    pub fn preview_upgrade(
        &self,
        source: ContentInstance,
        target: GameSelection,
    ) -> Result<InstanceUpgradePlan, String> {
        let target = target.0;
        let started = Instant::now();
        let content = &self.content;
        let _hold = content.hold_upgrade_source(&source).map_err(message)?;
        let expected = UpgradeSource::capture(content, &source)?;
        validate_target(&expected, &target)?;
        let target = carry_adjuncts(expected.game().as_ref(), target);
        let (mods, catalog_incomplete) = self
            .events
            .runtime()
            .drive_owner_work(content.plan_upgrade_mods(&source, &target))
            .map_err(message)?;
        tracing::info!(
            mods = mods.len(),
            duration_ms = started.elapsed().as_secs_f64() * 1000.0,
            "instance upgrade preview prepared"
        );
        Ok(InstanceUpgradePlan {
            source,
            expected,
            target,
            mods,
            catalog_incomplete,
        })
    }

    // no-trace: the existing upgrade task reports its lifecycle and outcome through the download center.
    pub fn upgrade(
        &self,
        plan: &InstanceUpgradePlan,
        name: String,
        mode: InstanceUpgradeMode,
        downloads: DownloadOptions,
        progress: impl FnMut(InstanceUpgradeProgress),
    ) -> Result<PathBuf, String> {
        if !is_visible_instance_name(&name) {
            return Err("Enter an instance name.".into());
        }
        if !plan.supports_in_place() && matches!(mode, InstanceUpgradeMode::InPlace { .. }) {
            return Err("Minecraft instances can only be upgraded as workspace copies.".into());
        }
        let mut planned = vec![StageKind::ContentFiles];
        planned.extend(super::GAME_STAGES);
        planned.push(StageKind::Publish);
        let owner = self
            .events
            .begin_download(DownloadTaskKind::ContentUpgrade, &name, &planned)
            .map_err(message)?;
        let stages = owner.stages();
        stages.set_artwork(crate::desktop::downloads::TaskArtwork {
            instance: Some(plan.source.directory().to_owned()),
            ..Default::default()
        });
        let result = self.run_upgrade(plan, name, mode, downloads, &stages, progress);
        owner.finish(match &result {
            Ok(_) => TaskOutcome::Completed,
            Err(_) if stages.cancellation().is_cancelled() => TaskOutcome::Cancelled,
            Err(_) => TaskOutcome::Failed,
        });
        result
    }

    fn run_upgrade(
        &self,
        plan: &InstanceUpgradePlan,
        name: String,
        mode: InstanceUpgradeMode,
        downloads: DownloadOptions,
        stages: &TaskStages,
        mut progress: impl FnMut(InstanceUpgradeProgress),
    ) -> Result<PathBuf, String> {
        let _workspace = super::lock_active_workspace(&self.data)?;
        progress(InstanceUpgradeProgress::Copying);
        let (staged, profile, snapshot) = self.stage_upgrade(plan, name)?;
        progress(InstanceUpgradeProgress::PreparingMods);
        self.events
            .runtime()
            .drive_owner_work(apply_upgrade_mods(&self.data, &staged, &plan.mods, stages))
            .map_err(message)?;
        progress(InstanceUpgradeProgress::InstallingGame);
        validate_target(&plan.expected, &plan.target)?;
        let target = InstallTarget::build(&plan.target, true)
            .ok_or_else(|| "The target loader is not supported.".to_owned())?;
        let instance = matches!(&mode, InstanceUpgradeMode::InPlace { .. })
            .then(|| plan.source.key().map(|key| key.id()))
            .flatten();
        let version = InstallRequest::new(&self.data, target, downloads, &self.events)
            .map_err(message)?
            .with_instance(instance)
            .with_task(stages.clone())
            .with_mods_directory(ManagedFile::InstanceMods.path(staged.directory()))
            .prepare(|_| {})?;
        if !stages.begin_commit() {
            return Err("Upgrade cancelled.".into());
        }
        let publish = stages.stage(StageKind::Publish);
        publish.start();
        progress(InstanceUpgradeProgress::Publishing);
        let result = match mode {
            InstanceUpgradeMode::Copy => self.publish_upgrade_copy(staged, profile, &version),
            InstanceUpgradeMode::InPlace { backup_name } => self.publish_upgrade_in_place(
                plan,
                staged,
                profile,
                snapshot.ok_or("Only workspace instances can be upgraded in place.")?,
                &version,
                backup_name,
            ),
        };
        publish.settle(result.is_ok());
        result
    }

    fn stage_upgrade(
        &self,
        plan: &InstanceUpgradePlan,
        name: String,
    ) -> Result<(StagedProfile, Profile, Option<InstanceUpgradeSnapshot>), String> {
        let content = &self.content;
        let _hold = content.hold_upgrade_source(&plan.source).map_err(message)?;
        let staged = StagedProfile::new(self.data.path(DataPath::Profiles)).map_err(message)?;
        let (profile, snapshot) = match &plan.expected {
            UpgradeSource::Workspace(expected) => {
                let (profile, snapshot) = staged
                    .copy_for_upgrade(
                        &self.data,
                        plan.source.directory(),
                        expected,
                        name,
                        plan.target.clone(),
                    )
                    .map_err(message)?;
                (profile, Some(snapshot))
            }
            UpgradeSource::Minecraft(source) => {
                source.copy_to(staged.directory()).map_err(message)?;
                let profile =
                    Profile::new(name, Some(plan.target.clone())).with_memory(source.memory());
                (profile, None)
            }
        };
        verify_upgrade_mods(&staged, &plan.mods).map_err(message)?;
        Ok((staged, profile, snapshot))
    }

    fn publish_upgrade_copy(
        &self,
        staged: StagedProfile,
        profile: Profile,
        version_id: &str,
    ) -> Result<PathBuf, String> {
        let id = InstanceId::from_profile(profile.id()).ok_or("Invalid profile identity.")?;
        let instances = DesktopInstances::new(self.data.clone(), &self.events);
        let commits = instances
            .begin_change(CommitSelection::MayChange)
            .map_err(message)?;
        let path = staged
            .publish_installed(profile, version_id, None)
            .map_err(message)?;
        commits.publish(Some(id), InstanceChange::Created(InstanceCreation::Upgrade));
        Ok(path)
    }

    fn publish_upgrade_in_place(
        &self,
        plan: &InstanceUpgradePlan,
        staged: StagedProfile,
        profile: Profile,
        snapshot: InstanceUpgradeSnapshot,
        version: &str,
        backup_name: String,
    ) -> Result<PathBuf, String> {
        let content = &self.content;
        let hold = content.hold_upgrade_source(&plan.source).map_err(message)?;
        let instances = DesktopInstances::new(self.data.clone(), &self.events);
        let commits = instances
            .begin_change(CommitSelection::Preserve)
            .map_err(message)?;
        let id = plan.source.key().ok_or("Invalid profile identity.")?.id();
        staged
            .publish_upgrade_in_place(snapshot, profile, version, backup_name)
            .map_err(message)?;
        drop(hold);
        commits.publish(Some(id), InstanceChange::Upgraded);
        Ok(plan.source.directory().to_path_buf())
    }
}

fn carry_adjuncts(source: Option<&Game>, mut target: Game) -> Game {
    let Some(source) = source else {
        return target;
    };
    let same_version = source.minecraft == target.minecraft;
    let primary = target
        .loader
        .as_ref()
        .and_then(|loader| axlauncher_spi::LoaderKind::parse(&loader.kind));
    for adjunct in source.adjuncts() {
        if let Some(version) = carried_adjunct(adjunct, primary, same_version) {
            target = target.with_adjunct(adjunct.kind.clone(), version);
        }
    }
    target
}

fn carried_adjunct(
    adjunct: &axlauncher_state::profile::Loader,
    primary: Option<axlauncher_spi::LoaderKind>,
    same_version: bool,
) -> Option<Option<String>> {
    let Some(kind) = axlauncher_spi::LoaderKind::parse(&adjunct.kind) else {
        return (same_version && carries_companion(&adjunct.kind, primary))
            .then(|| adjunct.version.clone());
    };
    (loader_support::is_adjunct(kind)
        && primary.is_some_and(|primary| loader_support::supports_adjunct(primary, kind)))
    .then(|| match same_version {
        true => adjunct.version.clone(),
        false => None,
    })
}

fn carries_companion(kind: &str, primary: Option<axlauncher_spi::LoaderKind>) -> bool {
    let fabric = primary.is_some_and(|primary| primary == axlauncher_spi::LoaderKind::Fabric);
    if kind == super::fabric_api::KIND {
        return fabric;
    }
    kind == super::optifabric::kind_name()
        && matches!(
            primary,
            Some(axlauncher_spi::LoaderKind::Fabric | axlauncher_spi::LoaderKind::LegacyFabric)
        )
}

fn validate_target(expected: &UpgradeSource, game: &Game) -> Result<InstallTarget, String> {
    let source = expected
        .game()
        .ok_or_else(|| "The instance has no Minecraft version.".to_owned())?;
    if source.is_runtime_isolated() {
        return Err("Instances with an isolated game runtime cannot be upgraded yet.".into());
    }
    if !is_version_id(&game.minecraft) {
        return Err("Choose a valid Minecraft version.".into());
    }
    let target = InstallTarget::for_game(game)
        .ok_or_else(|| "The target loader is not supported.".to_owned())?;
    if InstallTarget::for_game(&source).is_some_and(|source| source.key() == target.key()) {
        return Err("Choose a different Minecraft version or loader build.".into());
    }
    Ok(target)
}

fn message(error: impl ToString) -> String {
    error.to_string()
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/installation/upgrade.rs"]
mod tests;
