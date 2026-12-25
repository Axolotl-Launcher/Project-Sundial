// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Choose an instance match first, then offer the other releases loaded by the catalog.

use axlauncher_core::desktop::content_catalog::{
    ProjectDetails, Relation, SearchTarget, VersionSummary, dependency_target,
};

pub(super) struct Release {
    pub(super) id: String,
    pub(super) number: String,
    pub(super) target: Option<SearchTarget>,
    pub(super) links: Vec<Relation>,
}

impl Release {
    fn new(version: &VersionSummary, target: Option<SearchTarget>) -> Self {
        Self {
            id: version.id.clone(),
            number: version.number.clone(),
            target: target.or_else(|| default_target(version)),
            links: version.relations.clone(),
        }
    }

    pub(super) fn context(&self) -> Option<String> {
        let target = self.target.as_ref()?;
        let game = target.minecraft();
        Some(match target.loaders().first() {
            Some(loader) => format!(
                "{game} · {}",
                crate::discover::project_labels::loader_label(loader)
            ),
            None => game.to_owned(),
        })
    }

    pub(super) fn label(&self) -> String {
        match self.context() {
            Some(tag) => format!("{} · {tag}", self.number),
            None => self.number.clone(),
        }
    }
}

fn default_target(version: &VersionSummary) -> Option<SearchTarget> {
    let game = version
        .game_versions
        .iter()
        .filter_map(|v| {
            let key = v
                .split('.')
                .map(str::parse::<u32>)
                .collect::<Result<Vec<_>, _>>()
                .ok()?;
            Some((key, v))
        })
        .max_by(|(a, _), (b, _)| a.cmp(b))?
        .1;
    Some(dependency_target(
        game,
        version.loaders.first().map(String::as_str),
    ))
}

pub(super) fn initial(details: &ProjectDetails) -> (Vec<Release>, Option<&'static str>) {
    let mut versions = Vec::new();
    let notice = match (&details.matching_release, details.preview_target.clone()) {
        (Ok(Some(v)), target) => {
            versions.push(Release::new(v, target));
            None
        }
        (Ok(None), Some(_)) => Some("discover.related.no-match"),
        (Err(_), Some(_)) => Some("discover.related.failed"),
        _ => None,
    };
    if let Ok(page) = &details.versions {
        append(&mut versions, &details.project.id, &page.items);
    }
    (versions, notice)
}

pub(super) fn append(versions: &mut Vec<Release>, project: &str, page: &[VersionSummary]) {
    let mut seen = versions
        .iter()
        .map(|v| v.id.clone())
        .collect::<std::collections::BTreeSet<_>>();
    versions.extend(
        page.iter()
            .filter(|v| v.project_id == project && seen.insert(v.id.clone()))
            .map(|v| Release::new(v, None)),
    );
}
