// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeSet;
use std::time::SystemTime;

use axlauncher_domain::pack::PackPath;
use axlauncher_storage::{InstanceTree, TreeFile};

use super::categories;

pub(super) struct Exportable {
    pub(super) files: Vec<TreeFile>,
    pub(super) protected: usize,
    pub(super) skipped: usize,
}

pub(super) struct Candidate {
    pub(super) path: PackPath,
    pub(super) disabled: bool,
    pub(super) size: u64,
    pub(super) modified: Option<SystemTime>,
}

impl Candidate {
    pub(super) fn disk_name(&self) -> String {
        if self.disabled {
            format!("{}.disabled", self.path.as_str())
        } else {
            self.path.as_str().to_owned()
        }
    }
}

pub(super) struct Selection {
    pub(super) files: Vec<Candidate>,
    pub(super) skipped: usize,
    pub(super) duplicates: usize,
    pub(super) missing: usize,
}

pub(super) fn exportable(tree: InstanceTree) -> Exportable {
    let total = tree.files.len();
    let files: Vec<TreeFile> = tree
        .files
        .into_iter()
        .filter(|file| !categories::protected(&file.path))
        .collect();
    Exportable {
        protected: total - files.len(),
        files,
        skipped: tree.skipped,
    }
}

pub(super) fn selected(tree: InstanceTree, requested: &BTreeSet<String>) -> Selection {
    let exportable = exportable(tree);
    let mut selection = Selection {
        files: Vec::with_capacity(requested.len()),
        skipped: 0,
        duplicates: 0,
        missing: requested.len(),
    };
    let mut parsed = Vec::with_capacity(requested.len());
    for file in exportable.files {
        if !requested.contains(&file.path) {
            continue;
        }
        selection.missing -= 1;
        let (enabled, disabled) = split_disabled(&file.path);
        match PackPath::parse(enabled) {
            Ok(path) => parsed.push(Candidate {
                path,
                disabled,
                size: file.size,
                modified: file.modified,
            }),
            Err(_) => selection.skipped += 1,
        }
    }
    let enabled: BTreeSet<String> = parsed
        .iter()
        .filter(|candidate| !candidate.disabled)
        .map(|candidate| candidate.path.as_str().to_owned())
        .collect();
    for candidate in parsed {
        if candidate.disabled && enabled.contains(candidate.path.as_str()) {
            selection.duplicates += 1;
            continue;
        }
        selection.files.push(candidate);
    }
    selection
}

fn split_disabled(path: &str) -> (&str, bool) {
    match path.strip_suffix(".disabled") {
        Some(enabled) if !enabled.is_empty() && !enabled.ends_with('/') => (enabled, true),
        _ => (path, false),
    }
}
