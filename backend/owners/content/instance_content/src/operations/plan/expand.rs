// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_domain::content::{Platform, ProjectRef, VersionRef};
use std::collections::BTreeSet;

use axlauncher_content_index::{Dependency, DependencyKind, Target};
use futures::{StreamExt, stream};

use crate::{
    operations::{
        ChannelPolicy, PublishedVersion, VersionLookup, VersionLookupError, lookup_versions,
        pick_version,
    },
    ports::{CurseForgeCatalog, ModrinthCatalog},
};

use super::{
    ContentPlan, InstalledFile, InstalledSet, PlanNote, PlanNoteKind, PlanRequest, PlanTooLarge,
    Suggestion, Unresolved, UnresolvedReason, identity::Identity, substitutes,
};

#[path = "expand/mismatch.rs"]
mod mismatch;
#[path = "expand/root.rs"]
mod root;
#[path = "expand/selection.rs"]
mod selection;
#[path = "expand/traversal.rs"]
mod traversal;

const MAX_PLAN_PROJECTS: usize = 256;
const MAX_CONCURRENT: usize = 8;

struct Need {
    parent: Option<ProjectRef>,
    project: Option<ProjectRef>,
    version: Option<VersionRef>,
    optional: bool,
    selected: bool,
}

impl Need {
    fn root(project: ProjectRef) -> Self {
        Self {
            parent: None,
            project: Some(project),
            version: None,
            optional: false,
            selected: true,
        }
    }

    fn dependency(parent: &ProjectRef, dependency: Dependency) -> Option<Self> {
        match dependency.kind {
            DependencyKind::Required | DependencyKind::Optional => Some(Self {
                parent: Some(parent.clone()),
                project: dependency.project,
                version: dependency.version,
                optional: dependency.kind == DependencyKind::Optional,
                selected: false,
            }),
            DependencyKind::Embedded | DependencyKind::Incompatible => None,
        }
    }
}

struct Resolver<'a, M, C> {
    modrinth: Option<&'a M>,
    curseforge: &'a C,
    target: Target,
    installed: InstalledSet,
    accepted: BTreeSet<ProjectRef>,
    identity: Identity,
}

struct Traversal<B> {
    seen: BTreeSet<ProjectRef>,
    unknown: BTreeSet<VersionRef>,
    plan: ContentPlan<B>,
    accepted: Vec<Need>,
}

enum Lookup {
    Pinned(Box<PublishedVersion>),
    Project(ProjectRef),
}

pub(super) async fn resolve<B>(
    modrinth: Option<&impl ModrinthCatalog>,
    curseforge: &impl CurseForgeCatalog,
    request: PlanRequest<B>,
) -> Result<ContentPlan<B>, PlanTooLarge> {
    let roots = request.roots.into_iter().map(Need::root).collect();
    let resolver = Resolver {
        modrinth,
        curseforge,
        target: request.target,
        installed: request.installed,
        accepted: request.accepted_optionals.into_iter().collect(),
        identity: Identity::new(request.equivalences),
    };
    let mut traversal = Traversal {
        seen: BTreeSet::new(),
        unknown: BTreeSet::new(),
        plan: ContentPlan::new(request.basis),
        accepted: Vec::new(),
    };
    resolver.walk(&mut traversal, roots).await?;
    let required = traversal.seen.clone();
    while !traversal.accepted.is_empty() {
        let accepted = std::mem::take(&mut traversal.accepted);
        resolver.walk(&mut traversal, accepted).await?;
    }
    traversal.plan.sort();
    traversal.plan.retain_optional(
        |project| {
            let taken = if resolver.accepted.contains(project) {
                &required
            } else {
                &traversal.seen
            };
            !taken.iter().any(|other| resolver.matches(project, other))
                && !resolver.installed(project).is_some_and(|file| file.enabled)
        },
        |left, right| resolver.matches(left, right),
    );
    traversal
        .plan
        .resolve_sources(|left, right| resolver.matches(left, right));
    Ok(traversal.plan)
}

impl<M: ModrinthCatalog, C: CurseForgeCatalog> Resolver<'_, M, C> {
    async fn walk<B>(
        &self,
        state: &mut Traversal<B>,
        mut level: Vec<Need>,
    ) -> Result<(), PlanTooLarge> {
        while !level.is_empty() {
            level = self.expand(state, level).await?;
        }
        Ok(())
    }

    async fn expand<B>(
        &self,
        state: &mut Traversal<B>,
        level: Vec<Need>,
    ) -> Result<Vec<Need>, PlanTooLarge> {
        let ids: BTreeSet<_> = level
            .iter()
            .filter_map(|need| need.version.clone())
            .collect();
        if ids.len() > MAX_PLAN_PROJECTS {
            return Err(PlanTooLarge);
        }
        let pinned = lookup_versions(self.modrinth, self.curseforge, &ids).await;
        let mut pending = Vec::new();
        let mut enables = Vec::new();
        for need in level {
            pending.extend(self.prepare(state, need, &pinned, &mut enables)?);
        }
        let choices = stream::iter(pending.into_iter().map(|(choice, selected)| async move {
            let requested = match &choice {
                Lookup::Project(project) if selected => Some(project.clone()),
                _ => None,
            };
            (self.select(choice, selected).await, requested)
        }))
        .buffered(MAX_CONCURRENT);
        futures::pin_mut!(choices);
        let mut next = self.enable_dependencies(state, enables).await;
        while let Some((choice, requested)) = choices.next().await {
            next.extend(state.record(choice, requested.as_ref()));
        }
        Ok(next)
    }

    fn prepare<B>(
        &self,
        state: &mut Traversal<B>,
        need: Need,
        pins: &VersionLookup,
        enables: &mut Vec<InstalledFile>,
    ) -> Result<Option<(Lookup, bool)>, PlanTooLarge> {
        let pin = need
            .version
            .as_ref()
            .and_then(|reference| pins.get(reference));
        let pinned_project = pin
            .and_then(|result| result.as_ref().ok())
            .map(|version| version.record.project.clone())
            .or_else(|| self.installed_project_for(need.version.as_ref()));
        let Some(project) = need.project.or(pinned_project) else {
            state.record_unknown(need.version.filter(|_| !need.optional), need.parent, pin)?;
            return Ok(None);
        };
        if let Some(parent) = need.parent {
            state
                .plan
                .add_source(parent, project.clone(), need.optional);
        }
        if need.optional {
            self.record_suggestion(state, project, need.version);
            return Ok(None);
        }
        if !state.admit(&project, |other| self.matches(&project, other))? {
            return Ok(None);
        }
        let installed = self.installed(&project);
        if let Some(file) = installed.filter(|file| file.enabled) {
            state.plan.add_installed(file.clone());
            return Ok(None);
        }
        if let Some(file) = installed {
            enables.push(file.clone());
            return Ok(None);
        }
        let choice = self.pinned_or_project(state, project, need.version, pin);
        Ok(Some((choice, need.selected)))
    }

    async fn enable_dependencies<B>(
        &self,
        state: &mut Traversal<B>,
        enables: Vec<InstalledFile>,
    ) -> Vec<Need> {
        let ids = enables
            .iter()
            .filter_map(|file| file.version.clone())
            .collect();
        let versions = lookup_versions(self.modrinth, self.curseforge, &ids).await;
        enables
            .into_iter()
            .flat_map(|file| state.record_enable(file, &versions))
            .collect()
    }

    fn record_suggestion<B>(
        &self,
        state: &mut Traversal<B>,
        project: ProjectRef,
        version: Option<VersionRef>,
    ) {
        if self.accepted.contains(&project)
            && !state.seen.iter().any(|seen| self.matches(&project, seen))
            && self.installed(&project).is_none_or(|file| !file.enabled)
        {
            let mut need = Need::root(project.clone());
            need.version.clone_from(&version);
            state.accepted.push(need);
        }
        state.plan.add_suggestion(Suggestion { project, version });
    }

    fn installed(&self, project: &ProjectRef) -> Option<&InstalledFile> {
        self.installed
            .0
            .iter()
            .filter(|file| self.matches(project, &file.project))
            .min_by_key(|file| (!file.enabled, &file.path))
    }

    fn matches(&self, project: &ProjectRef, other: &ProjectRef) -> bool {
        self.identity.matches(project, other)
            || substitutes::counterpart(&self.target, project)
                .is_some_and(|alternative| self.identity.matches(&alternative, other))
    }

    fn installed_project_for(&self, version: Option<&VersionRef>) -> Option<ProjectRef> {
        let version = version?;
        self.installed
            .0
            .iter()
            .find(|file| file.version.as_ref() == Some(version))
            .map(|file| file.project.clone())
    }

    fn pinned_or_project<B>(
        &self,
        state: &mut Traversal<B>,
        project: ProjectRef,
        requested: Option<VersionRef>,
        pin: Option<&Result<PublishedVersion, VersionLookupError>>,
    ) -> Lookup {
        if let Some(Ok(version)) = pin
            && version.belongs_to(&project)
            && pick_version(
                std::slice::from_ref(version),
                &self.target,
                ChannelPolicy::Alpha,
            )
            .is_some()
        {
            return Lookup::Pinned(Box::new(version.clone()));
        }
        if requested.is_some() {
            state.plan.add_note(PlanNote {
                project: project.clone(),
                kind: PlanNoteKind::PinnedFallback,
            });
        }
        Lookup::Project(project)
    }

    async fn select(&self, lookup: Lookup, selected: bool) -> Result<PublishedVersion, Unresolved> {
        let project = match lookup {
            Lookup::Pinned(version) => return Ok(*version),
            Lookup::Project(project) => project,
        };
        let result = if selected {
            self.select_root(&project).await
        } else {
            self.choose_dependency(&project).await
        };
        match result {
            Err(mut error) if error.reason == UnresolvedReason::NoCompatibleVersion => {
                error.reason = self.mismatch(&project).await;
                Err(error)
            }
            other => other,
        }
    }
}
