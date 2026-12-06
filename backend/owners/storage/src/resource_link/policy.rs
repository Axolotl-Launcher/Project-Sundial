// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Which link targets the launcher treats as its own shared storage.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::{DataDir, RunMode};

/// How an existing directory entry relates to a managed share link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    NotALink,
    Managed,
    Wild,
}

/// The share roots a managed link may target.
///
/// L0 `share` is always allowed. A registered portable package contributes its
/// whole root so links into its own `share` or profile content stay managed.
#[derive(Debug, Clone)]
pub struct ShareLinkPolicy {
    global_share: Option<PathBuf>,
    portable_roots: Vec<PathBuf>,
}

impl ShareLinkPolicy {
    pub fn new(
        global_share: Option<PathBuf>,
        portable_roots: impl IntoIterator<Item = PathBuf>,
    ) -> Self {
        let global_share = global_share.map(|root| comparable(&root));
        let mut roots: Vec<_> = portable_roots
            .into_iter()
            .map(|root| comparable(&root))
            .collect();
        roots.sort();
        roots.dedup();
        Self {
            global_share,
            portable_roots: roots,
        }
    }

    /// The active snapshot's L0 share and the portable roots its owner supplied.
    pub fn for_data(data: &DataDir, portable_roots: impl IntoIterator<Item = PathBuf>) -> Self {
        let mut portable_roots = portable_roots.into_iter().collect::<Vec<_>>();
        if data.run_mode() == RunMode::Portable {
            portable_roots.push(normalize(data.layers().archive()));
        }
        Self::new(Some(data.global_share().to_path_buf()), portable_roots)
    }

    /// A policy that refuses every link, for callers without a data snapshot.
    pub fn deny_all() -> Self {
        Self {
            global_share: None,
            portable_roots: Vec::new(),
        }
    }

    pub fn global_share(&self) -> Option<&Path> {
        self.global_share.as_deref()
    }

    pub fn portable_roots(&self) -> &[PathBuf] {
        &self.portable_roots
    }

    pub fn roots(&self) -> impl Iterator<Item = &Path> {
        self.global_share
            .iter()
            .map(PathBuf::as_path)
            .chain(self.portable_roots.iter().map(PathBuf::as_path))
    }

    pub fn classify(&self, path: &Path) -> io::Result<LinkKind> {
        let metadata = fs::symlink_metadata(path)?;
        if !is_link(&metadata) {
            return Ok(LinkKind::NotALink);
        }
        let target = resolve_link_target(path)?;
        Ok(if self.allows(&target) {
            LinkKind::Managed
        } else {
            LinkKind::Wild
        })
    }

    pub fn allows(&self, target: &Path) -> bool {
        let target = comparable(target);
        self.roots().any(|root| is_within(root, &target))
    }

    /// Whether `path` lives inside the launcher-owned L0 shared store.
    pub fn in_global_share(&self, path: &Path) -> bool {
        self.global_share
            .as_deref()
            .is_some_and(|global| is_within(global, &comparable(path)))
    }

    pub fn is_managed(&self, path: &Path) -> io::Result<bool> {
        Ok(self.classify(path)? == LinkKind::Managed)
    }

    /// Confirms that following `path` stays inside a managed root.
    ///
    /// A real file is always followable; a link must resolve into this policy.
    /// Callers run this immediately before reading so a concurrently replaced
    /// entry cannot redirect the read outside the launcher's roots.
    pub fn verify_followable(&self, path: &Path) -> io::Result<()> {
        let metadata = fs::symlink_metadata(path)?;
        if !is_link(&metadata) {
            return Ok(());
        }
        match self.classify(path)? {
            LinkKind::Managed => Ok(()),
            LinkKind::Wild | LinkKind::NotALink => Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{} is a link outside managed share storage", path.display()),
            )),
        }
    }
}

/// Resolves a link target to an absolute, lexically normalized path.
pub(crate) fn resolve_link_target(path: &Path) -> io::Result<PathBuf> {
    let target = fs::read_link(path)?;
    let target = if target.is_absolute() {
        target
    } else {
        path.parent()
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?
            .join(target)
    };
    Ok(dunce::canonicalize(&target).unwrap_or_else(|_| normalize(&target)))
}

/// Whether an entry is a symbolic link, including a Windows reparse point.
pub(crate) fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn is_within(root: &Path, target: &Path) -> bool {
    let mut root_components = root.components();
    let mut target_components = target.components();
    loop {
        match (root_components.next(), target_components.next()) {
            (None, _) => return true,
            (Some(_), None) => return false,
            (Some(root), Some(target)) if same_component(root, target) => {}
            (Some(_), Some(_)) => return false,
        }
    }
}

fn same_component(left: Component<'_>, right: Component<'_>) -> bool {
    #[cfg(windows)]
    {
        left.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(&right.as_os_str().to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        left == right
    }
}

fn normalize(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        push_component(&mut normalized, component);
    }
    normalized
}

/// A spelling that compares equal to a resolved link target on this platform.
///
/// Windows may address the same directory through an 8.3 short name, so the
/// lexical fallback alone would not match a canonical destination.
fn comparable(path: &Path) -> PathBuf {
    let path = normalize(path);
    let mut suffix = Vec::new();
    let mut current = path.as_path();
    loop {
        if let Ok(canonical) = dunce::canonicalize(current) {
            return suffix
                .iter()
                .rev()
                .fold(canonical, |base, part| base.join(part));
        }
        let (Some(parent), Some(name)) = (current.parent(), current.file_name()) else {
            return path;
        };
        suffix.push(name);
        current = parent;
    }
}

fn push_component(normalized: &mut PathBuf, component: Component<'_>) {
    match component {
        Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
        Component::RootDir => normalized.push(Component::RootDir.as_os_str()),
        Component::CurDir => {}
        Component::ParentDir if !normalized.pop() => {
            normalized.push(Component::ParentDir.as_os_str());
        }
        Component::ParentDir => {}
        Component::Normal(name) => normalized.push(name),
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/storage/src/resource_link/policy.rs"]
mod tests;
