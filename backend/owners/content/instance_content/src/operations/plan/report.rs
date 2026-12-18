// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, BTreeSet};

use axlauncher_content_index::VersionRecord;
use axlauncher_domain::content::{Platform, ProjectRef, VersionRef};

use crate::operations::DownloadSource;

use super::InstalledFile;

pub struct PlannedInstall {
    pub record: VersionRecord,
    pub file_name: String,
    pub download: DownloadSource,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PlanNoteKind {
    Beta,
    Alpha,
    PinnedFallback,
    SourceFallback { requested: ProjectRef },
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PlanNote {
    pub project: ProjectRef,
    pub kind: PlanNoteKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnresolvedReason {
    NoCompatibleVersion,
    MinecraftVersion,
    Loader,
    ProjectUnavailable,
    ManualOnly,
    Catalog,
}

#[derive(Debug)]
pub struct Unresolved {
    pub project: Option<ProjectRef>,
    pub version: Option<VersionRef>,
    pub reason: UnresolvedReason,
    pub unavailable_fallback: Option<Platform>,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Suggestion {
    pub project: ProjectRef,
    pub version: Option<VersionRef>,
}

#[derive(Default)]
pub struct DependencySources {
    required: BTreeMap<ProjectRef, BTreeSet<ProjectRef>>,
    suggested: BTreeMap<ProjectRef, BTreeSet<ProjectRef>>,
    unidentified: BTreeMap<VersionRef, BTreeSet<ProjectRef>>,
}

impl DependencySources {
    pub fn required_by(&self, project: &ProjectRef) -> impl Iterator<Item = &ProjectRef> {
        self.required.get(project).into_iter().flatten()
    }

    pub fn suggested_by(&self, project: &ProjectRef) -> impl Iterator<Item = &ProjectRef> {
        self.suggested.get(project).into_iter().flatten()
    }

    pub fn unresolved_by(&self, item: &Unresolved) -> impl Iterator<Item = &ProjectRef> {
        item.project
            .as_ref()
            .and_then(|project| self.required.get(project))
            .or_else(|| {
                item.version
                    .as_ref()
                    .and_then(|version| self.unidentified.get(version))
            })
            .into_iter()
            .flatten()
    }
}

pub struct PlanParts<B> {
    pub sources: DependencySources,
    pub install: Vec<PlannedInstall>,
    pub enable: Vec<InstalledFile>,
    pub satisfied: Vec<InstalledFile>,
    pub unresolved: Vec<Unresolved>,
    pub optional: Vec<Suggestion>,
    pub notes: Vec<PlanNote>,
    pub total_bytes: u64,
    pub basis: B,
}

impl<B> PlanParts<B> {
    pub fn projects(&self) -> impl Iterator<Item = &ProjectRef> {
        self.install
            .iter()
            .map(|item| &item.record.project)
            .chain(
                self.satisfied
                    .iter()
                    .chain(&self.enable)
                    .map(|file| &file.project),
            )
            .chain(
                self.unresolved
                    .iter()
                    .filter_map(|item| item.project.as_ref()),
            )
            .chain(self.optional.iter().map(|item| &item.project))
    }
}

pub struct ContentPlan<B>(PlanParts<B>);

impl<B> ContentPlan<B> {
    pub(super) fn new(basis: B) -> Self {
        Self(PlanParts {
            sources: DependencySources::default(),
            install: Vec::new(),
            enable: Vec::new(),
            satisfied: Vec::new(),
            unresolved: Vec::new(),
            optional: Vec::new(),
            notes: Vec::new(),
            total_bytes: 0,
            basis,
        })
    }

    /// The resolved plan contents for binding to a desktop review session.
    pub fn into_parts(self) -> PlanParts<B> {
        self.0
    }

    pub fn install(&self) -> &[PlannedInstall] {
        &self.0.install
    }
    pub fn enable(&self) -> &[InstalledFile] {
        &self.0.enable
    }
    pub fn satisfied(&self) -> &[InstalledFile] {
        &self.0.satisfied
    }
    pub fn unresolved(&self) -> &[Unresolved] {
        &self.0.unresolved
    }
    pub fn optional(&self) -> &[Suggestion] {
        &self.0.optional
    }
    pub fn notes(&self) -> &[PlanNote] {
        &self.0.notes
    }
    pub fn total_bytes(&self) -> u64 {
        self.0.total_bytes
    }
    pub fn basis(&self) -> &B {
        &self.0.basis
    }

    pub(super) fn add_source(&mut self, parent: ProjectRef, project: ProjectRef, optional: bool) {
        let sources = &mut self.0.sources;
        let parents = if optional {
            &mut sources.suggested
        } else {
            &mut sources.required
        };
        parents.entry(project).or_default().insert(parent);
    }

    pub(super) fn add_unknown_source(&mut self, parent: ProjectRef, version: VersionRef) {
        self.0
            .sources
            .unidentified
            .entry(version)
            .or_default()
            .insert(parent);
    }

    /// Group incoming edges under the actual project shown in the review, including alternate sources.
    pub(super) fn resolve_sources(&mut self, matches: impl Fn(&ProjectRef, &ProjectRef) -> bool) {
        let parts = &mut self.0;
        let projects: Vec<_> = parts.projects().cloned().collect();
        let resolve = |project: &ProjectRef| {
            projects
                .iter()
                .find(|other| matches(project, other))
                .cloned()
        };
        remap_parents(&mut parts.sources.required, resolve);
        remap_parents(&mut parts.sources.suggested, resolve);
        let aliases = parts.optional.iter().filter_map(|item| {
            let project = &item.project;
            resolve(project)
                .filter(|actual| actual != project)
                .map(|actual| (project, actual))
        });
        for (project, actual) in aliases {
            let parents = parts
                .sources
                .suggested
                .get(&actual)
                .cloned()
                .unwrap_or_default();
            parts
                .sources
                .suggested
                .entry(project.clone())
                .or_default()
                .extend(parents);
        }
    }

    pub(super) fn add_install(&mut self, planned: PlannedInstall) {
        self.0.total_bytes = self.0.total_bytes.saturating_add(planned.download.size);
        self.0.install.push(planned);
    }

    pub(super) fn add_installed(&mut self, file: InstalledFile) {
        if file.enabled {
            self.0.satisfied.push(file);
        } else {
            self.0.enable.push(file);
        }
    }

    pub(super) fn add_unresolved(&mut self, item: Unresolved) {
        self.0.unresolved.push(item);
    }

    pub(super) fn add_suggestion(&mut self, suggestion: Suggestion) {
        self.0.optional.push(suggestion);
    }

    pub(super) fn add_note(&mut self, note: PlanNote) {
        self.0.notes.push(note);
    }

    pub(super) fn sort(&mut self) {
        self.0
            .install
            .sort_by(|left, right| left.record.project.cmp(&right.record.project));
        self.0
            .enable
            .sort_by(|left, right| left.path.cmp(&right.path));
        self.0
            .enable
            .dedup_by(|left, right| left.path == right.path);
        self.0
            .satisfied
            .sort_by(|left, right| left.path.cmp(&right.path));
        self.0
            .satisfied
            .dedup_by(|left, right| left.path == right.path);
        self.0.unresolved.sort_by(|left, right| {
            (&left.project, &left.version).cmp(&(&right.project, &right.version))
        });
        self.0.optional.sort_unstable();
        self.0.notes.sort_unstable();
        self.0.notes.dedup();
    }

    pub(super) fn retain_optional(
        &mut self,
        mut keep: impl FnMut(&ProjectRef) -> bool,
        matches: impl Fn(&ProjectRef, &ProjectRef) -> bool,
    ) {
        let mut shown = Vec::new();
        self.0.optional.retain(|suggestion| {
            let project = &suggestion.project;
            let show = keep(project) && !shown.iter().any(|other| matches(project, other));
            shown.extend(show.then(|| project.clone()));
            show
        });
    }
}

fn remap_parents(
    group: &mut BTreeMap<ProjectRef, BTreeSet<ProjectRef>>,
    resolve: impl Fn(&ProjectRef) -> Option<ProjectRef>,
) {
    for (project, parents) in std::mem::take(group) {
        let key = resolve(&project).unwrap_or(project);
        group.entry(key).or_default().extend(parents);
    }
}
