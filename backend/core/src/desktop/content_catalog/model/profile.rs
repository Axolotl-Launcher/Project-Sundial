// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Public project metadata shared by the preview and project page.

use axlauncher_spi::{curseforge::Mod, modrinth::Project};
use url::Url;

#[derive(Default)]
pub struct ProjectProfile {
    pub games: Vec<String>,
    pub loaders: Vec<String>,
    pub client: bool,
    pub server: bool,
    pub links: Vec<(ProjectLink, Url)>,
    pub contributors: Vec<Contributor>,
    pub license: Option<String>,
    pub published: Option<String>,
}

pub struct Contributor {
    pub name: String,
    pub avatar: Option<String>,
    pub role: Option<String>,
    pub organization: bool,
}

pub enum ProjectLink {
    Issues,
    Source,
    Wiki,
    Discord,
    Website,
    Donate(String),
}

impl ProjectProfile {
    pub(in crate::desktop::content_catalog) fn modrinth(project: &Project) -> Self {
        let supported =
            |side: &Option<String>| matches!(side.as_deref(), Some("required" | "optional"));
        let mut profile = Self {
            games: project.game_versions.iter().rev().cloned().collect(),
            loaders: project.loaders.clone(),
            client: supported(&project.client_side),
            server: supported(&project.server_side),
            license: project.license.as_ref().map(license_name),
            published: project.published.clone(),
            ..Self::default()
        };
        profile.link(ProjectLink::Issues, project.issues_url.as_deref());
        profile.link(ProjectLink::Source, project.source_url.as_deref());
        profile.link(ProjectLink::Wiki, project.wiki_url.as_deref());
        profile.link(ProjectLink::Discord, project.discord_url.as_deref());
        for donation in project.donation_urls.iter().flatten() {
            profile.link(
                ProjectLink::Donate(donation.platform.clone()),
                Some(&donation.url),
            );
        }
        profile
    }

    pub(in crate::desktop::content_catalog) fn curseforge(project: &Mod) -> Self {
        let tags = project
            .latest_files
            .iter()
            .flat_map(|file| file.game_versions.iter().cloned())
            .collect::<Vec<_>>();
        let mut profile = Self {
            loaders: axlauncher_instance_content::targets::project_loaders(
                &tags,
                &project.latest_files_indexes,
            ),
            published: project.date_created.clone(),
            contributors: project
                .authors
                .iter()
                .map(|author| Contributor {
                    name: author.name.clone(),
                    avatar: None,
                    role: None,
                    organization: false,
                })
                .collect(),
            ..Self::default()
        };
        profile.link(ProjectLink::Issues, project.links.issues_url.as_deref());
        profile.link(ProjectLink::Source, project.links.source_url.as_deref());
        profile.link(ProjectLink::Wiki, project.links.wiki_url.as_deref());
        profile.link(ProjectLink::Website, project.links.website_url.as_deref());
        let mut seen = std::collections::HashSet::new();
        profile.games = project
            .latest_files_indexes
            .iter()
            .filter(|index| seen.insert(&index.game_version))
            .map(|index| index.game_version.clone())
            .collect();
        if profile.games.is_empty() {
            profile.games = tags
                .iter()
                .filter(|tag| tag.starts_with(|c: char| c.is_ascii_digit()))
                .filter(|tag| seen.insert(*tag))
                .cloned()
                .collect();
        }
        profile
    }

    fn link(&mut self, kind: ProjectLink, raw: Option<&str>) {
        let Some(url) = raw.and_then(|value| Url::parse(value).ok()) else {
            return;
        };
        if matches!(url.scheme(), "http" | "https")
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none()
        {
            self.links.push((kind, url));
        }
    }
}

fn license_name(license: &axlauncher_spi::modrinth::ProjectLicense) -> String {
    if license.name.trim().is_empty() {
        license.id.trim_start_matches("LicenseRef-").to_owned()
    } else {
        license.name.clone()
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/backend/core/src/desktop/content_catalog/model/profile.rs"]
mod tests;
