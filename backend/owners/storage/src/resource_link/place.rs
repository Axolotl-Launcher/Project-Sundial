// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The placement cascade: share link, reflink, hard link, shared copy.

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
        RunMode::Portable => place_portable(capabilities, destination, sources),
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
    sources: &[PathBuf],
) -> io::Result<Placement> {
    for source in sources {
        let reflink = capabilities.reflink
            && capabilities.same_volume
            && link::same_volume(source, destination)
            && link::reflink_atomic(source, destination).is_ok();
        if reflink || link::copy_atomic(source, destination).is_ok() {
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
            && link::reflink_atomic(source, destination).is_ok();
        if cloned {
            return Ok(Placement::Reflink);
        }
        let hard_linked = same_volume
            && capabilities.hardlink
            && link::hard_link_atomic(source, destination).is_ok();
        if hard_linked {
            return Ok(Placement::HardLink);
        }
    }
    place_in_global_share(capabilities, policy, destination, sha1, sources)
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
    let Some((prefix, _)) = sha1.split_at_checked(2) else {
        return Ok(Placement::Missing);
    };
    let shared = global.join("content").join("sha1").join(prefix).join(sha1);
    if !shared.is_file() || !link::sha1_matches(&shared, sha1)? {
        let Some(source) = sources.first() else {
            return Ok(Placement::Missing);
        };
        link::copy_atomic(source, &shared)?;
    }
    if capabilities.symlink && link::replace_symlink(destination, &shared).is_ok() {
        return Ok(Placement::SharedCopy);
    }
    if link::copy_atomic(&shared, destination).is_ok() {
        return Ok(Placement::SharedCopy);
    }
    Ok(Placement::Missing)
}

/// Lands a verified copy of the expected entity, replacing a stale file.
fn copy_verified(destination: &Path, sha1: &str, sources: &[PathBuf]) -> io::Result<Placement> {
    if destination.is_file() && link::sha1_matches(destination, sha1)? {
        return Ok(Placement::SharedCopy);
    }
    match sources.first() {
        Some(source) if link::copy_atomic(source, destination).is_ok() => Ok(Placement::SharedCopy),
        _ => Ok(Placement::Missing),
    }
}
