// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The placement cascade: share link, reflink, hard link, shared copy.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::LinkCapabilities;
use super::link;
use super::policy::ShareLinkPolicy;
use crate::RunMode;

/// How a resource reached its destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    Symlink,
    Reflink,
    HardLink,
    SharedCopy,
    PortableCopy,
    Missing,
}

pub(super) fn place(
    capabilities: &LinkCapabilities,
    mode: RunMode,
    policy: &ShareLinkPolicy,
    destination: &Path,
    sha1: &str,
    sources: &[PathBuf],
) -> io::Result<Placement> {
    if sources.is_empty() {
        return Ok(Placement::Missing);
    }
    match mode {
        RunMode::Portable => place_portable(capabilities, destination, sha1, sources),
        RunMode::Installed => place_installed(capabilities, policy, destination, sha1, sources),
    }
}

pub(super) fn verified_sources(
    destination: &Path,
    sha1: &str,
    sources: &[PathBuf],
) -> io::Result<Vec<PathBuf>> {
    let mut verified = Vec::new();
    for source in sources {
        let same = same_file::is_same_file(source, destination).unwrap_or(false);
        if !same && source.is_file() && link::sha1_matches(source, sha1)? {
            verified.push(source.clone());
        }
    }
    Ok(verified)
}

fn place_portable(
    capabilities: &LinkCapabilities,
    destination: &Path,
    sha1: &str,
    sources: &[PathBuf],
) -> io::Result<Placement> {
    for source in sources {
        let reflink = capabilities.reflink
            && capabilities.same_volume
            && link::same_volume(source, destination)
            && link::reflink_atomic_verified(source, destination, sha1).is_ok();
        if reflink || link::copy_atomic_verified(source, destination, Some(sha1)).is_ok() {
            return Ok(Placement::PortableCopy);
        }
    }
    Ok(Placement::Missing)
}

fn place_installed(
    capabilities: &LinkCapabilities,
    policy: &ShareLinkPolicy,
    destination: &Path,
    sha1: &str,
    sources: &[PathBuf],
) -> io::Result<Placement> {
    for source in sources {
        let linked = capabilities.symlink && link::replace_symlink(destination, source).is_ok();
        if linked {
            return Ok(Placement::Symlink);
        }
        let same_volume = capabilities.same_volume && link::same_volume(source, destination);
        let cloned = same_volume
            && capabilities.reflink
            && link::reflink_atomic_verified(source, destination, sha1).is_ok();
        if cloned {
            return Ok(Placement::Reflink);
        }
        let hard_linked = same_volume
            && capabilities.hardlink
            && can_hard_link(policy, source)?
            && link::hard_link_atomic(source, destination).is_ok();
        if hard_linked {
            return Ok(Placement::HardLink);
        }
    }
    place_in_global_share(capabilities, policy, destination, sha1, sources)
}

/// A hard link shares one inode, so a writable source would let the installed
/// copy change the source bytes. Only a source the launcher cannot write, or
/// one in its own shared store, may be hard-linked.
fn can_hard_link(policy: &ShareLinkPolicy, source: &Path) -> io::Result<bool> {
    if policy.in_global_share(source) {
        return Ok(true);
    }
    Ok(fs::metadata(source)?.permissions().readonly())
}

fn place_in_global_share(
    capabilities: &LinkCapabilities,
    policy: &ShareLinkPolicy,
    destination: &Path,
    sha1: &str,
    sources: &[PathBuf],
) -> io::Result<Placement> {
    let Some(global) = policy.global_share() else {
        return Ok(Placement::Missing);
    };
    if destination.starts_with(global) {
        return copy_verified(destination, sha1, sources);
    }
    let Some(shared) = shared_object(policy, sha1) else {
        return Ok(Placement::Missing);
    };
    if !shared.is_file() || !link::sha1_matches(&shared, sha1)? {
        let Some(source) = sources.first() else {
            return Ok(Placement::Missing);
        };
        link::copy_atomic_verified(source, &shared, Some(sha1))?;
    }
    if capabilities.symlink && link::replace_symlink(destination, &shared).is_ok() {
        return Ok(Placement::SharedCopy);
    }
    if link::copy_atomic_verified(&shared, destination, Some(sha1)).is_ok() {
        return Ok(Placement::SharedCopy);
    }
    Ok(Placement::Missing)
}

/// The L0 content-addressed location of one verified entity.
pub(super) fn shared_object(policy: &ShareLinkPolicy, sha1: &str) -> Option<PathBuf> {
    let global = policy.global_share()?;
    let (prefix, _) = sha1.split_at_checked(2)?;
    Some(global.join("content").join("sha1").join(prefix).join(sha1))
}

/// Moves a verified download outside L0 share into it, then links it back.
pub(super) fn adopt_shared(
    policy: &ShareLinkPolicy,
    mode: RunMode,
    path: &Path,
    sha1: &str,
) -> io::Result<()> {
    if mode != RunMode::Installed || policy.in_global_share(path) {
        return Ok(());
    }
    if !link::is_real_file(path)? || !link::sha1_matches(path, sha1)? {
        return Ok(());
    }
    let Some(shared) = shared_object(policy, sha1) else {
        return Ok(());
    };
    if !shared.is_file() || !link::sha1_matches(&shared, sha1)? {
        link::copy_atomic_verified(path, &shared, Some(sha1))?;
    }
    link::replace_symlink(path, &shared)
}

/// Lands a verified copy of the expected entity, replacing a stale file.
fn copy_verified(destination: &Path, sha1: &str, sources: &[PathBuf]) -> io::Result<Placement> {
    if destination.is_file() && link::sha1_matches(destination, sha1)? {
        return Ok(Placement::SharedCopy);
    }
    match sources.first() {
        Some(source) if link::copy_atomic_verified(source, destination, Some(sha1)).is_ok() => {
            Ok(Placement::SharedCopy)
        }
        _ => Ok(Placement::Missing),
    }
}
