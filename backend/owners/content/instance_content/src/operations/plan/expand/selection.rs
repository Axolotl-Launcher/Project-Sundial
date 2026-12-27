// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    CurseForgeCatalog, ModrinthCatalog, Platform, ProjectRef, PublishedVersion, Resolver,
    Unresolved, UnresolvedReason, substitutes,
};
use crate::operations::{CandidateError, DependencyRank, compatible_versions};
use axlauncher_content_index::Channel;
use axlauncher_spi::{curseforge as cf, modrinth as mr};

impl<M: ModrinthCatalog, C: CurseForgeCatalog> Resolver<'_, M, C> {
    pub(super) async fn choose_dependency(
        &self,
        project: &ProjectRef,
    ) -> Result<PublishedVersion, Unresolved> {
        let alternative = substitutes::counterpart(&self.target, project);
        let preferred = self
            .identity
            .counterparts(project)
            .filter(|candidate| candidate.platform() == Some(Platform::Modrinth))
            .chain(alternative.as_ref());
        best_dependency(preferred, project, async |candidate| {
            self.choose(candidate).await
        })
        .await
    }

    pub(super) async fn choose(
        &self,
        project: &ProjectRef,
    ) -> Result<PublishedVersion, Unresolved> {
        let unresolved = |reason| Unresolved {
            project: Some(project.clone()),
            version: None,
            reason,
            unavailable_fallback: None,
        };
        let versions = compatible_versions(self.modrinth, self.curseforge, project, &self.target)
            .await
            .map_err(|error| unresolved(catalog_reason(error)))?;
        versions
            .iter()
            .filter(|version| crate::targets::matches_target(&version.record, &self.target, false))
            .min_by_key(|version| {
                let record = &version.record;
                DependencyRank::new(
                    Some(record.channel),
                    &self.target,
                    &record.loaders,
                    record.file_name.is_some(),
                    Some(record.published_at),
                )
                .key(record.reference.id())
            })
            .cloned()
            .ok_or_else(|| unresolved(UnresolvedReason::NoCompatibleVersion))
    }
}

pub(super) fn catalog_reason(error: CandidateError) -> UnresolvedReason {
    match error {
        CandidateError::Modrinth(mr::CatalogError::NotFound)
        | CandidateError::CurseForge(cf::CatalogError::NotFound) => {
            UnresolvedReason::ProjectUnavailable
        }
        _ => {
            tracing::debug!(%error, "could not query catalog versions");
            UnresolvedReason::Catalog
        }
    }
}

async fn best_dependency<'a>(
    preferred: impl Iterator<Item = &'a ProjectRef>,
    project: &ProjectRef,
    choose: impl AsyncFn(&ProjectRef) -> Result<PublishedVersion, Unresolved>,
) -> Result<PublishedVersion, Unresolved> {
    let mut preview: Option<PublishedVersion> = None;
    let mut unavailable_fallback = None;
    for candidate in preferred {
        let version = match choose(candidate).await {
            Ok(version) => version,
            Err(error) if error.reason == UnresolvedReason::Catalog => {
                unavailable_fallback = unavailable_fallback.or(candidate.platform());
                continue;
            }
            Err(_) => continue,
        };
        if version.download.is_none() {
            continue;
        }
        if version.record.channel == Channel::Release {
            return Ok(version);
        }
        if preview
            .as_ref()
            .is_none_or(|best| version.record.channel < best.record.channel)
        {
            preview = Some(version);
        }
    }
    let original = choose(project).await;
    match &original {
        Ok(version) if version.download.is_some() && version.record.channel == Channel::Release => {
            return original;
        }
        Err(error) if error.reason == UnresolvedReason::Catalog => return original,
        _ => {}
    }
    // An offline source might have a release. Only fall back to a preview
    // after the catalogs we consulted can rule out a release.
    if unavailable_fallback.is_some() {
        return Err(Unresolved {
            project: Some(project.clone()),
            version: None,
            reason: UnresolvedReason::Catalog,
            unavailable_fallback,
        });
    }
    if let Some(preview) = preview
        && original.as_ref().ok().is_none_or(|version| {
            version.download.is_none() || preview.record.channel <= version.record.channel
        })
    {
        return Ok(preview);
    }
    original
}
