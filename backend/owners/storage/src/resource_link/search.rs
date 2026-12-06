// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Bounded local search for an entity with an expected SHA-1.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::link;
use super::policy::ShareLinkPolicy;

const MAX_WALK_ENTRIES: usize = 4096;

pub(crate) fn find_source(
    policy: &ShareLinkPolicy,
    expected: &str,
    tail: Option<&Path>,
) -> io::Result<Option<PathBuf>> {
    let mut candidates = deterministic_candidates(policy, expected, tail);
    candidates.sort();
    candidates.dedup();
    for candidate in candidates {
        if candidate.is_file() && link::sha1_matches(&candidate, expected)? {
            return Ok(Some(candidate));
        }
    }
    walk_for_hash(policy, expected)
}

pub(crate) fn find_all(
    policy: &ShareLinkPolicy,
    expected: &str,
    tail: Option<&Path>,
) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut candidates = deterministic_candidates(policy, expected, tail);
    candidates.sort();
    candidates.dedup();
    for candidate in candidates {
        if candidate.is_file() && link::sha1_matches(&candidate, expected)? {
            found.push(candidate);
        }
    }
    if found.is_empty()
        && let Some(path) = walk_for_hash(policy, expected)?
    {
        found.push(path);
    }
    Ok(found)
}

/// The path after `.axolotl/share` in a managed target.
pub(crate) fn share_tail(target: &Path) -> Option<PathBuf> {
    let components: Vec<_> = target.components().collect();
    for (index, pair) in components.windows(2).enumerate() {
        if pair[0].as_os_str() == ".axolotl" && pair[1].as_os_str() == "share" {
            return Some(components[index + 2..].iter().collect());
        }
    }
    None
}

pub(crate) fn relocation_candidates(policy: &ShareLinkPolicy, old_target: &Path) -> Vec<PathBuf> {
    let share_tail = share_tail(old_target);
    let mut candidates = Vec::new();
    if let Some(global) = policy.global_share()
        && let Some(tail) = &share_tail
    {
        candidates.push(global.join(tail));
    }
    for root in policy.portable_roots() {
        if let Ok(relative) = old_target.strip_prefix(root) {
            candidates.push(root.join(relative));
        }
        if let Some(tail) = &share_tail {
            candidates.push(root.join(".axolotl").join("share").join(tail));
            candidates.push(root.join(tail));
        }
    }
    candidates
}

fn deterministic_candidates(
    policy: &ShareLinkPolicy,
    expected: &str,
    tail: Option<&Path>,
) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(global) = policy.global_share() {
        push_share_candidates(&mut candidates, global, expected, tail);
    }
    for root in policy.portable_roots() {
        push_share_candidates(
            &mut candidates,
            &root.join(".axolotl").join("share"),
            expected,
            tail,
        );
        if let Some(tail) = tail {
            candidates.push(root.join(tail));
        }
    }
    candidates
}

fn push_share_candidates(
    candidates: &mut Vec<PathBuf>,
    share: &Path,
    expected: &str,
    tail: Option<&Path>,
) {
    if let Some(tail) = tail {
        candidates.push(share.join(tail));
    }
    if let Some((prefix, _)) = expected.split_at_checked(2) {
        candidates.push(
            share
                .join("content")
                .join("sha1")
                .join(prefix)
                .join(expected),
        );
        candidates.push(
            share
                .join("assets")
                .join("objects")
                .join(prefix)
                .join(expected),
        );
    }
    candidates.push(
        share
            .join("natives")
            .join("archive")
            .join(format!("{expected}.jar")),
    );
}

fn walk_for_hash(policy: &ShareLinkPolicy, expected: &str) -> io::Result<Option<PathBuf>> {
    let mut seen = 0usize;
    for root in policy.roots() {
        if let Some(found) = walk_root(root, expected, &mut seen)? {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

fn walk_root(root: &Path, expected: &str, seen: &mut usize) -> io::Result<Option<PathBuf>> {
    for directory in walk_roots(root) {
        if let Some(found) = walk_directory(&directory, expected, seen)? {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

fn walk_roots(root: &Path) -> Vec<PathBuf> {
    let mut roots = vec![root.to_path_buf()];
    let axolotl = root.join(".axolotl");
    for child in ["share", "profiles"] {
        let candidate = axolotl.join(child);
        if candidate.is_dir() {
            roots.push(candidate);
        }
    }
    roots
}

fn walk_directory(root: &Path, expected: &str, seen: &mut usize) -> io::Result<Option<PathBuf>> {
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        if let Some(path) = walk_entries(&directory, expected, seen, &mut pending)? {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

fn walk_entries(
    directory: &Path,
    expected: &str,
    seen: &mut usize,
    pending: &mut Vec<PathBuf>,
) -> io::Result<Option<PathBuf>> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    for entry in entries {
        let path = entry?.path();
        *seen += 1;
        if *seen > MAX_WALK_ENTRIES {
            return Ok(None);
        }
        let metadata = fs::symlink_metadata(&path)?;
        if metadata.is_dir() && !metadata.file_type().is_symlink() {
            pending.push(path);
        } else if metadata.is_file() && link::sha1_matches(&path, expected)? {
            return Ok(Some(path));
        }
    }
    Ok(None)
}
