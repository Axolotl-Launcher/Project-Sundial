// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    BTreeMap, BTreeSet, ContentBasis, DesktopCurseForge, DesktopModrinth, Platform, ProjectDetails,
    ProjectRef, plan,
};
use axlauncher_spi::modrinth::ProjectKey;

pub(super) async fn load(
    client: Option<&DesktopModrinth>,
    plan: &plan::PlanParts<ContentBasis>,
) -> BTreeMap<ProjectRef, ProjectDetails> {
    let projects: BTreeSet<_> = plan.projects().collect();
    let modern: Vec<_> = projects
        .iter()
        .filter(|item| item.platform() == Some(Platform::Modrinth))
        .filter_map(|item| ProjectKey::new(item.id()).ok())
        .collect();
    let forge: Vec<_> = projects
        .iter()
        .filter(|item| item.platform() == Some(Platform::CurseForge))
        .filter_map(|item| item.id().parse().ok())
        .collect();
    let (modern, forge) = tokio::join!(modern_projects(client, &modern), forge_projects(&forge));
    modern.into_iter().chain(forge).collect()
}

fn modrinth_details(project: axlauncher_spi::modrinth::Project) -> (ProjectRef, ProjectDetails) {
    let reference = ProjectRef::new(Platform::Modrinth, project.id);
    (
        reference,
        ProjectDetails {
            name: project.title,
            icon: project.icon_url,
        },
    )
}

fn curseforge_details(project: axlauncher_spi::curseforge::Mod) -> (ProjectRef, ProjectDetails) {
    let reference = ProjectRef::new(Platform::CurseForge, project.id);
    (
        reference,
        ProjectDetails {
            name: project.name,
            icon: project
                .logo
                .map(|logo| logo.thumbnail_url.unwrap_or(logo.url)),
        },
    )
}

async fn modern_projects(
    client: Option<&DesktopModrinth>,
    projects: &[ProjectKey],
) -> Vec<(ProjectRef, ProjectDetails)> {
    let Some(client) = client.filter(|_| !projects.is_empty()) else {
        return Vec::new();
    };
    match client.get_projects_batched(projects).await {
        Ok(projects) => projects.into_iter().map(modrinth_details).collect(),
        Err(error) => {
            tracing::debug!(%error, "could not read Modrinth names for content review");
            Vec::new()
        }
    }
}

async fn forge_projects(projects: &[u32]) -> Vec<(ProjectRef, ProjectDetails)> {
    if projects.is_empty() {
        return Vec::new();
    }
    match DesktopCurseForge.get_mods(projects).await {
        Ok(projects) => projects.into_iter().map(curseforge_details).collect(),
        Err(error) => {
            tracing::debug!(%error, "could not read CurseForge names for content review");
            Vec::new()
        }
    }
}

impl super::ContentPlan {
    // no-trace: projects the resolved install list without I/O.
    pub fn installs(&self) -> impl Iterator<Item = (&ProjectRef, &str, &str)> {
        self.downloads().iter().map(|item| {
            (
                &item.record.project,
                item.record.label.as_str(),
                item.file_name.as_str(),
            )
        })
    }
    // no-trace: iterates the existing enable list without modifying files.
    pub fn enables(&self) -> impl Iterator<Item = (&ProjectRef, &str)> {
        self.0
            .resolved
            .enable
            .iter()
            .map(|file| (&file.project, file.path.as_str()))
    }
    // no-trace: reads dependencies already satisfied in the resolved plan.
    pub fn satisfied(&self) -> impl Iterator<Item = (&ProjectRef, &str)> {
        self.0
            .resolved
            .satisfied
            .iter()
            .map(|file| (&file.project, file.path.as_str()))
    }
    // no-trace: looks up a planned download size in memory.
    pub fn install_bytes(&self, project: &ProjectRef) -> Option<u64> {
        self.downloads()
            .iter()
            .find(|item| &item.record.project == project)
            .map(|item| item.download.size)
    }
    // no-trace: reads a cached display name from the immutable plan.
    pub fn project_name(&self, project: &ProjectRef) -> Option<&str> {
        self.0.projects.get(project).map(|item| item.name.as_str())
    }
    fn item_name<'a>(&'a self, project: &ProjectRef, path: &'a str) -> &'a str {
        self.project_name(project)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| path.rsplit('/').next().unwrap_or(path))
    }

    pub(in crate::desktop::events::content::operations) fn download_summary(
        &self,
    ) -> (String, crate::desktop::downloads::TaskArtwork) {
        (
            format_item_names(self.item_names()),
            self.download_artwork(),
        )
    }

    fn download_artwork(&self) -> crate::desktop::downloads::TaskArtwork {
        use crate::desktop::downloads::{TASK_ICON_LIMIT, TaskArtwork};
        TaskArtwork {
            instance: Some(self.0.instance.directory().to_owned()),
            icons: self
                .icons()
                .take(TASK_ICON_LIMIT)
                .map(str::to_owned)
                .collect(),
            ..TaskArtwork::default()
        }
    }

    fn item_names(&self) -> impl Iterator<Item = &str> {
        self.installs()
            .map(|(project, _, file)| self.item_name(project, file))
            .chain(
                self.enables()
                    .map(|(project, path)| self.item_name(project, path)),
            )
    }

    fn icons(&self) -> impl Iterator<Item = &str> {
        self.downloads()
            .iter()
            .filter_map(|item| self.0.projects.get(&item.record.project)?.icon.as_deref())
    }
}

fn format_item_names<'a>(mut names: impl Iterator<Item = &'a str>) -> String {
    let mut label = names.by_ref().take(3).collect::<Vec<_>>().join("、");
    if names.next().is_some() {
        label.push('…');
    }
    label
}
