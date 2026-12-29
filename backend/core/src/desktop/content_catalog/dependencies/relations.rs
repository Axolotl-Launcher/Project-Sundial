// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Read-only project relationships. Never add optional links to a download plan.

use super::super::{
    ProjectKind, ProjectSummary, Provider, Relation, SearchOrder, SearchTarget, VersionSummary,
    curseforge, dependencies, modrinth,
};
use crate::desktop::{DesktopRuntime, curseforge::DesktopCurseForge, modrinth::DesktopModrinth};
use axlauncher_spi::modrinth::{FacetField, ProjectKey, SearchResult, VersionId};
use std::collections::{BTreeSet, HashMap};

#[derive(Clone)]
pub struct RelatedProject {
    pub id: Option<String>,
    pub name: String,
    pub icon_url: Option<String>,
    pub relation: Relation,
}

pub struct PackPage {
    pub packs: Vec<ProjectSummary>,
    pub next: Option<u32>,
}

fn pack_search(
    id: &str,
    offset: u32,
) -> Result<axlauncher_spi::modrinth::Search, axlauncher_spi::modrinth::CatalogError> {
    ProjectKey::new(id)?;
    let mut request = modrinth::search_request(
        String::new(),
        ProjectKind::Modpack,
        SearchOrder::Downloads,
        None,
        offset,
    )?;
    request.require_any([
        modrinth::equals(FacetField::RequiredDependencyProjectIds, id),
        modrinth::equals(FacetField::EmbeddedDependencyProjectIds, id),
    ]);
    Ok(request)
}

pub fn containing_packs(
    runtime: &DesktopRuntime,
    id: &str,
    offset: u32,
) -> Result<PackPage, String> {
    let search = pack_search(id, offset).map_err(|e| e.to_string())?;
    let SearchResult::Offset(page) = runtime
        .wait_local_background(DesktopModrinth.search(search))
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?
    else {
        return Err("Unexpected Modrinth search result".into());
    };
    let next = page.next_offset().filter(|&next| next > offset);
    let packs = page
        .into_hits()
        .into_iter()
        .filter(|hit| hit.project_id != id)
        .map(|hit| modrinth::project_hit(hit, Provider::Modrinth))
        .collect();
    Ok(PackPage { packs, next })
}

pub fn related_projects(
    runtime: &DesktopRuntime,
    provider: Provider,
    relations: Vec<Relation>,
) -> Result<Vec<RelatedProject>, String> {
    runtime
        .wait_local_background(describe(provider, relations))
        .map_err(|error| error.to_string())?
}

async fn describe(
    provider: Provider,
    mut relations: Vec<Relation>,
) -> Result<Vec<RelatedProject>, String> {
    if relations.is_empty() {
        return Ok(Vec::new());
    }
    if provider == Provider::Modrinth {
        identify(&mut relations).await.map_err(|e| e.to_string())?;
    }
    let ids = relations
        .iter()
        .filter_map(|entry| entry.project_id.as_deref())
        .collect::<BTreeSet<_>>();
    let projects = match provider {
        Provider::Modrinth => {
            let keys: Vec<_> = ids
                .iter()
                .filter_map(|id| ProjectKey::new(*id).ok())
                .collect();
            DesktopModrinth
                .get_projects_batched(&keys)
                .await
                .map_err(|e| e.to_string())?
                .into_iter()
                .map(|p| modrinth::project_summary(p, provider))
                .collect()
        }
        Provider::CurseForge => {
            let ids: Vec<_> = ids.iter().filter_map(|id| id.parse::<u32>().ok()).collect();
            let mut rows = Vec::new();
            for batch in ids.chunks(50) {
                let mods = DesktopCurseForge
                    .get_mods(batch)
                    .await
                    .map_err(|e| e.to_string())?;
                rows.extend(mods.into_iter().map(curseforge::project_summary));
            }
            rows
        }
        Provider::BbsMc => Vec::new(),
    };
    Ok(join(relations, projects))
}

async fn identify(
    relations: &mut [Relation],
) -> Result<(), axlauncher_spi::modrinth::CatalogError> {
    let pins = relations
        .iter()
        .filter(|r| r.project_id.is_none())
        .filter_map(|r| VersionId::new(r.version_id.as_deref()?).ok())
        .collect::<Vec<_>>();
    if pins.is_empty() {
        return Ok(());
    }
    let ids: HashMap<_, _> = DesktopModrinth
        .get_versions_batched(&pins)
        .await?
        .into_iter()
        .map(|v| (v.id, v.project_id))
        .collect();
    for link in relations.iter_mut().filter(|r| r.project_id.is_none()) {
        link.project_id = link
            .version_id
            .as_ref()
            .and_then(|key| ids.get(key))
            .cloned();
    }
    Ok(())
}

fn join(relations: Vec<Relation>, projects: Vec<ProjectSummary>) -> Vec<RelatedProject> {
    let map: HashMap<_, _> = projects.iter().map(|p| (&p.id, p)).collect();
    let mut seen = BTreeSet::new();
    relations
        .into_iter()
        .filter(|r| seen.insert(r.clone()))
        .map(|relation| {
            let id = relation.project_id.clone();
            let project = id.as_ref().and_then(|id| map.get(id));
            let name = project
                .map(|p| p.name.clone())
                .or_else(|| id.clone())
                .or_else(|| relation.version_id.clone())
                .unwrap_or_default();
            let icon_url = project.and_then(|p| p.icon_url.clone());
            RelatedProject {
                id,
                name,
                icon_url,
                relation,
            }
        })
        .collect()
}

pub fn indirect_relations(
    runtime: &DesktopRuntime,
    provider: Provider,
    link: Relation,
    target: Option<SearchTarget>,
) -> Result<Option<(String, Vec<RelatedProject>)>, String> {
    runtime
        .wait_local_background(async move {
            let Some(id) = link.project_id else {
                return Ok(None);
            };
            let child =
                child_version(provider, &id, link.version_id.as_deref(), target.as_ref()).await?;
            let Some(version) = child.filter(|v| v.project_id == id) else {
                return Ok(None);
            };
            let children = describe(provider, version.relations).await?;
            Ok(Some((version.number, children)))
        })
        .map_err(|error| error.to_string())?
}

async fn child_version(
    provider: Provider,
    id: &str,
    pin: Option<&str>,
    target: Option<&SearchTarget>,
) -> Result<Option<VersionSummary>, String> {
    if let (Provider::Modrinth, Some(pin)) = (provider, pin) {
        let key = VersionId::new(pin).map_err(|e| e.to_string())?;
        let version = DesktopModrinth
            .get_version(key)
            .await
            .map_err(|e| e.to_string())?;
        return Ok((version.id == pin).then(|| modrinth::version_summary(version)));
    }
    let Some(target) = target else {
        return Ok(None);
    };
    dependencies::matching_child(provider, id, target).await
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/core/src/desktop/content_catalog/dependencies/relations.rs"]
mod tests;
