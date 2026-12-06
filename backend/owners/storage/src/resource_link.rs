// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Resource placement and managed-link repair across the shared roots.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::{DataDir, RunMode};

mod link;
mod place;
mod policy;
mod search;

pub use place::Placement;
pub use policy::{LinkKind, ShareLinkPolicy};

/// The result of checking one link before use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HealOutcome {
    Intact,
    Relocated,
    Relinked,
    Unresolved,
    Wild,
}

/// Counts from one resource tree repair pass.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HealSummary {
    pub intact: usize,
    pub repaired: usize,
    pub unresolved: usize,
    pub wild: usize,
    /// Links whose entity is absent from every local root.
    pub missing: Vec<PathBuf>,
}

/// The filesystem capabilities a placement attempt may use.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LinkCapabilities {
    pub symlink: bool,
    pub reflink: bool,
    pub hardlink: bool,
    pub same_volume: bool,
}

impl Default for LinkCapabilities {
    fn default() -> Self {
        Self {
            symlink: true,
            reflink: true,
            hardlink: true,
            same_volume: true,
        }
    }
}

/// Places shared entities and repairs links that lost their target.
#[derive(Debug, Clone)]
pub struct ResourceLinker {
    policy: ShareLinkPolicy,
    mode: RunMode,
    capabilities: LinkCapabilities,
}

impl ResourceLinker {
    /// Builds a linker from the snapshot and the portable roots its owner resolves.
    pub fn for_data(data: &DataDir, portable_roots: impl IntoIterator<Item = PathBuf>) -> Self {
        Self {
            policy: ShareLinkPolicy::for_data(data, portable_roots),
            mode: data.run_mode(),
            capabilities: LinkCapabilities::default(),
        }
    }

    pub fn new(policy: ShareLinkPolicy, mode: RunMode) -> Self {
        Self {
            policy,
            mode,
            capabilities: LinkCapabilities::default(),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_capabilities(mut self, capabilities: LinkCapabilities) -> Self {
        self.capabilities = capabilities;
        self
    }

    /// Reads metadata through a managed link and refuses a wild one.
    pub fn metadata(&self, path: &Path) -> io::Result<Option<fs::Metadata>> {
        let metadata = fs::symlink_metadata(path)?;
        if !policy::is_link(&metadata) {
            return Ok(Some(metadata));
        }
        match self.policy.classify(path)? {
            LinkKind::Managed => fs::metadata(path).map(Some),
            LinkKind::Wild => Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{} is a link outside managed share storage", path.display()),
            )),
            LinkKind::NotALink => Ok(Some(metadata)),
        }
    }

    /// Unlinks a managed link without touching its target.
    pub fn unlink_managed(&self, path: &Path) -> io::Result<bool> {
        if self.policy.classify(path)? != LinkKind::Managed {
            return Ok(false);
        }
        fs::remove_file(path)?;
        Ok(true)
    }

    /// Places `sha1` at `destination` using the mode's cascade.
    pub fn place(
        &self,
        destination: &Path,
        sha1: &str,
        sources: &[PathBuf],
    ) -> io::Result<Placement> {
        let sources = place::verified_sources(destination, sha1, sources)?;
        place::place(
            &self.capabilities,
            self.mode,
            &self.policy,
            destination,
            sha1,
            &sources,
        )
    }

    /// Restores a missing or broken managed entry when a local entity exists.
    pub fn ensure_file(&self, path: &Path, sha1: &str, tail: Option<&Path>) -> io::Result<bool> {
        match self.heal(path, Some(sha1))? {
            HealOutcome::Intact | HealOutcome::Relocated | HealOutcome::Relinked => {
                return Ok(true);
            }
            HealOutcome::Wild => return Ok(false),
            HealOutcome::Unresolved => {}
        }
        if path.is_file() && link::sha1_matches(path, sha1)? {
            return Ok(true);
        }
        let sources: Vec<_> = search::find_known(&self.policy, sha1, tail)?
            .into_iter()
            .collect();
        Ok(self.place(path, sha1, &sources)? != Placement::Missing)
    }

    /// Restores a missing entry from deterministic locations only.
    ///
    /// Bulk callers use this so a missing file never triggers a full hashing
    /// walk; the entry stays in their download queue when no known copy exists.
    pub fn restore_known(&self, path: &Path, sha1: &str, tail: Option<&Path>) -> io::Result<bool> {
        if path.is_file() && link::sha1_matches(path, sha1)? {
            return Ok(true);
        }
        let sources: Vec<_> = search::find_known(&self.policy, sha1, tail)?
            .into_iter()
            .collect();
        Ok(self.place(path, sha1, &sources)? != Placement::Missing)
    }

    /// Moves downloaded bytes into L0 share and links `path` back to them.
    ///
    /// A download that landed outside the launcher's shared tree (an external
    /// Minecraft root) is adopted once verified, so the next repair can reuse it.
    pub fn adopt_shared(&self, path: &Path, sha1: &str) -> io::Result<()> {
        place::adopt_shared(&self.policy, self.mode, path, sha1)
    }

    /// Relocates or relinks a broken managed entry, then reports its state.
    pub fn heal(&self, path: &Path, expected: Option<&str>) -> io::Result<HealOutcome> {
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(HealOutcome::Unresolved);
            }
            Err(error) => return Err(error),
        };
        if !policy::is_link(&metadata) {
            return self.intact_real_file(path, expected);
        }
        let old_target = policy::resolve_link_target(path)?;
        if let Some(outcome) = self.classify_for_heal(path, &old_target, expected)? {
            return Ok(outcome);
        }
        if self.target_is_usable(path, expected)? {
            return Ok(HealOutcome::Intact);
        }
        let Some(expected) = expected else {
            return Ok(HealOutcome::Unresolved);
        };
        if let Some(candidate) = self.find_relocation(&old_target, expected)? {
            self.point_at(path, &candidate, Some(expected))?;
            return Ok(HealOutcome::Relocated);
        }
        if let Some(source) = search::find_source(
            &self.policy,
            expected,
            search::share_tail(&old_target).as_deref(),
        )? {
            self.point_at(path, &source, Some(expected))?;
            return Ok(HealOutcome::Relinked);
        }
        Ok(HealOutcome::Unresolved)
    }

    fn classify_for_heal(
        &self,
        path: &Path,
        old_target: &Path,
        expected: Option<&str>,
    ) -> io::Result<Option<HealOutcome>> {
        Ok(match self.policy.classify(path)? {
            LinkKind::Wild => Some(self.heal_dangling(path, old_target, expected)?),
            LinkKind::Managed => None,
            LinkKind::NotALink => Some(self.intact_real_file(path, expected)?),
        })
    }

    /// A dangling link is adopted only when a live registered root holds a
    /// verified copy of the expected entity at the same share-relative path.
    fn heal_dangling(
        &self,
        path: &Path,
        old_target: &Path,
        expected: Option<&str>,
    ) -> io::Result<HealOutcome> {
        let adoptable = !path.exists() && search::share_tail(old_target).is_some();
        let Some(expected) = expected.filter(|_| adoptable) else {
            return Ok(HealOutcome::Wild);
        };
        match self.find_relocation(old_target, expected)? {
            Some(candidate) => {
                self.point_at(path, &candidate, Some(expected))?;
                Ok(HealOutcome::Relocated)
            }
            None => Ok(HealOutcome::Wild),
        }
    }

    fn find_relocation(&self, old_target: &Path, expected: &str) -> io::Result<Option<PathBuf>> {
        let mut candidates = search::relocation_candidates(&self.policy, old_target);
        candidates.sort_unstable();
        candidates.dedup();
        self.first_verified(candidates, expected)
    }

    fn first_verified(
        &self,
        candidates: impl IntoIterator<Item = PathBuf>,
        expected: &str,
    ) -> io::Result<Option<PathBuf>> {
        let mut found = None;
        for candidate in candidates {
            found = found.or(self
                .verify_candidate(&candidate, expected)?
                .then_some(candidate));
        }
        Ok(found)
    }

    fn verify_candidate(&self, candidate: &Path, expected: &str) -> io::Result<bool> {
        Ok(link::is_real_file(candidate)? && link::sha1_matches(candidate, expected)?)
    }

    /// Repairs links below the known instance content directories.
    pub fn heal_tree(
        &self,
        directory: &Path,
        expected: impl Fn(&Path) -> Option<String>,
    ) -> io::Result<HealSummary> {
        let mut summary = HealSummary::default();
        let mut pending = vec![directory.to_path_buf()];
        while let Some(current) = pending.pop() {
            self.heal_directory(&current, &mut pending, &mut summary, &expected)?;
        }
        Ok(summary)
    }

    fn heal_directory(
        &self,
        current: &Path,
        pending: &mut Vec<PathBuf>,
        summary: &mut HealSummary,
        expected: &impl Fn(&Path) -> Option<String>,
    ) -> io::Result<()> {
        let entries = match fs::read_dir(current) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        for entry in entries {
            let path = entry?.path();
            let metadata = fs::symlink_metadata(&path)?;
            self.visit_entry(path, &metadata, pending, summary, expected)?;
        }
        Ok(())
    }

    fn visit_entry(
        &self,
        path: PathBuf,
        metadata: &fs::Metadata,
        pending: &mut Vec<PathBuf>,
        summary: &mut HealSummary,
        expected: &impl Fn(&Path) -> Option<String>,
    ) -> io::Result<()> {
        let linked = policy::is_link(metadata);
        if metadata.is_dir() && !linked {
            pending.extend(content_directory(&path).then_some(path));
            return Ok(());
        }
        if !linked {
            return Ok(());
        }
        let hash = expected(&path);
        let outcome = self.heal(&path, hash.as_deref())?;
        record_heal(summary, path, outcome);
        Ok(())
    }

    fn intact_real_file(&self, path: &Path, expected: Option<&str>) -> io::Result<HealOutcome> {
        if !path.is_file() {
            return Ok(HealOutcome::Unresolved);
        }
        Ok(if self.matches_expected(path, expected)? {
            HealOutcome::Intact
        } else {
            HealOutcome::Unresolved
        })
    }

    /// A portable package keeps an independent entity; an install may link.
    fn point_at(&self, path: &Path, source: &Path, expected: Option<&str>) -> io::Result<()> {
        if self.mode == RunMode::Portable {
            link::copy_atomic_verified(source, path, expected)?;
            return Ok(());
        }
        link::replace_symlink(path, source)
    }

    fn target_is_usable(&self, path: &Path, expected: Option<&str>) -> io::Result<bool> {
        let metadata = match fs::metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error),
        };
        if !metadata.is_file() {
            return Ok(false);
        }
        self.matches_expected(path, expected)
    }

    fn matches_expected(&self, path: &Path, expected: Option<&str>) -> io::Result<bool> {
        match expected {
            Some(expected) => link::sha1_matches(path, expected),
            None => Ok(true),
        }
    }
}
fn content_directory(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    if name.eq_ignore_ascii_case("saves") {
        return true;
    }
    let parent_is_saves = path
        .parent()
        .and_then(|parent| parent.file_name())
        .and_then(|parent| parent.to_str())
        .is_some_and(|parent| parent.eq_ignore_ascii_case("saves"));
    matches!(
        name.to_ascii_lowercase().as_str(),
        "mods" | "resourcepacks" | "shaderpacks" | "datapacks" | "saves" | "schematics"
    ) || (parent_is_saves && !name.is_empty())
}

fn record_heal(summary: &mut HealSummary, path: PathBuf, outcome: HealOutcome) {
    match outcome {
        HealOutcome::Intact => summary.intact += 1,
        HealOutcome::Relocated | HealOutcome::Relinked => summary.repaired += 1,
        HealOutcome::Unresolved => {
            summary.unresolved += 1;
            summary.missing.push(path);
        }
        HealOutcome::Wild => summary.wild += 1,
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/storage/src/resource_link.rs"]
mod tests;
