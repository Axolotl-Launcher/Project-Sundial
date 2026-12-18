// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{CurseForgeCatalog, ModrinthCatalog, Platform, ProjectRef, Resolver, UnresolvedReason};
use crate::operations::CandidateError;
use axlauncher_spi::{curseforge as cf, modrinth as mr};

impl<M: ModrinthCatalog, C: CurseForgeCatalog> Resolver<'_, M, C> {
    /// Only probe the game without a loader once all compatible sources have failed.
    pub(super) async fn mismatch(&self, project: &ProjectRef) -> UnresolvedReason {
        match has_game_version(
            self.modrinth,
            self.curseforge,
            project,
            self.target.minecraft(),
        )
        .await
        {
            Ok(false) => UnresolvedReason::MinecraftVersion,
            Ok(true) if !crate::targets::is_pack(&self.target) => UnresolvedReason::Loader,
            Ok(true) => UnresolvedReason::NoCompatibleVersion,
            Err(error) => {
                tracing::debug!(%error, "could not narrow down the version mismatch");
                UnresolvedReason::NoCompatibleVersion
            }
        }
    }
}

async fn has_game_version(
    modrinth: Option<&impl ModrinthCatalog>,
    curseforge: &impl CurseForgeCatalog,
    project: &ProjectRef,
    game: &str,
) -> Result<bool, CandidateError> {
    match project.platform().ok_or(CandidateError::UnknownProject)? {
        Platform::Modrinth => {
            let catalog = modrinth.ok_or(CandidateError::UnknownProject)?;
            let filters = mr::VersionFilters {
                game_versions: vec![game.to_owned()],
                limit: Some(1),
                ..Default::default()
            };
            let key = mr::ProjectKey::new(project.id())?;
            let versions = catalog.project_versions(&key, &filters).await?;
            Ok(versions.iter().any(|version| {
                version.project_id == project.id()
                    && version.game_versions.iter().any(|tag| tag == game)
            }))
        }
        Platform::CurseForge => {
            let id = project
                .id()
                .parse()
                .map_err(|_| CandidateError::UnknownProject)?;
            let filters = cf::FileFilters {
                game_version: Some(game.to_owned()),
                ..Default::default()
            };
            let files = curseforge
                .project_files(id, &filters, cf::PageRequest::new(0, 1)?)
                .await?;
            Ok(files
                .into_items()
                .iter()
                .any(|file| file.mod_id == id && file.game_versions.iter().any(|tag| tag == game)))
        }
    }
}
