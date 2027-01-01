// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeSet;

use axlauncher_core::desktop::modpacks::{ExportCandidate, ModpackExportSnapshot};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ExportDraft {
    groups: BTreeSet<usize>,
    included: BTreeSet<String>,
    excluded: BTreeSet<String>,
}

impl ExportDraft {
    pub(crate) fn new(snapshot: &ModpackExportSnapshot) -> Self {
        let groups = snapshot
            .groups
            .iter()
            .enumerate()
            .filter(|(_, group)| group.category.selected_by_default())
            .map(|(index, _)| index)
            .collect();
        Self {
            groups,
            ..Self::default()
        }
    }

    pub(crate) fn contains(&self, file: &ExportCandidate) -> bool {
        if self.excluded.contains(&file.path) {
            return false;
        }
        self.included.contains(&file.path) || (file.follows_group && self.has_group(file.group))
    }

    pub(crate) fn has_group(&self, group: usize) -> bool {
        self.groups.contains(&group)
    }

    pub(crate) fn set_groups(&mut self, groups: impl IntoIterator<Item = usize>, selected: bool) {
        let groups: BTreeSet<usize> = groups.into_iter().collect();
        if selected {
            self.groups.extend(groups);
        } else {
            self.groups.retain(|group| !groups.contains(group));
        }
    }

    pub(crate) fn set_files<'a>(
        &mut self,
        files: impl IntoIterator<Item = &'a ExportCandidate>,
        selected: bool,
    ) {
        for file in files {
            self.set_file(file, selected);
        }
    }

    fn set_file(&mut self, file: &ExportCandidate, selected: bool) {
        if self.contains(file) == selected {
            return;
        }
        let by_group = file.follows_group && self.has_group(file.group);
        let (changes, reverted) = if selected {
            (&mut self.included, &mut self.excluded)
        } else {
            (&mut self.excluded, &mut self.included)
        };
        reverted.remove(&file.path);
        if by_group != selected {
            changes.insert(file.path.clone());
        }
    }

    pub(crate) fn restore(&mut self) {
        self.included.clear();
        self.excluded.clear();
    }

    pub(crate) fn has_manual_changes(&self) -> bool {
        !self.included.is_empty() || !self.excluded.is_empty()
    }

    pub(crate) fn selected_paths(&self, files: &[ExportCandidate]) -> Vec<String> {
        files
            .iter()
            .filter(|file| self.contains(file))
            .map(|file| file.path.clone())
            .collect()
    }

    pub(crate) fn tally<'a>(&self, files: impl IntoIterator<Item = &'a ExportCandidate>) -> Tally {
        files.into_iter().fold(Tally::default(), |tally, file| {
            tally.with(file.size, self.contains(file))
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Tally {
    pub(crate) selected: usize,
    pub(crate) total: usize,
    pub(crate) bytes: u64,
    pub(crate) total_bytes: u64,
}

impl Tally {
    fn with(self, size: u64, selected: bool) -> Self {
        let bytes = if selected { size } else { 0 };
        Self {
            selected: self.selected + usize::from(selected),
            total: self.total + 1,
            bytes: self.bytes + bytes,
            total_bytes: self.total_bytes + size,
        }
    }

    pub(crate) fn state(self) -> axlauncher_ui::CheckboxState {
        use axlauncher_ui::CheckboxState;
        match self.selected {
            0 => CheckboxState::Unchecked,
            selected if selected == self.total => CheckboxState::Checked,
            _ => CheckboxState::Indeterminate,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FolderEntry<'a> {
    Folder { name: &'a str, path: String },
    File(&'a ExportCandidate),
}

pub(crate) fn folder_entries<'a>(
    files: &'a [ExportCandidate],
    folder: &str,
) -> Vec<FolderEntry<'a>> {
    let mut folders = BTreeSet::new();
    let mut entries = Vec::new();
    let inside = files
        .iter()
        .filter(|file| folder.is_empty() || below(&file.path, folder));
    for file in inside {
        let rest = relative(&file.path, folder);
        match rest.split_once('/') {
            Some((name, _)) => {
                folders.insert(name);
            }
            None => entries.push(FolderEntry::File(file)),
        }
    }
    let mut listing: Vec<FolderEntry<'a>> = folders
        .into_iter()
        .map(|name| FolderEntry::Folder {
            name,
            path: join(folder, name),
        })
        .collect();
    listing.extend(entries);
    listing
}

pub(crate) fn files_below<'a>(
    files: &'a [ExportCandidate],
    folder: &'a str,
) -> impl Iterator<Item = &'a ExportCandidate> + 'a {
    files
        .iter()
        .filter(move |file| folder.is_empty() || below(&file.path, folder))
}

pub(crate) fn search<'a>(
    files: &'a [ExportCandidate],
    query: &'a str,
) -> impl Iterator<Item = &'a ExportCandidate> + 'a {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    files.iter().filter(move |file| {
        let path = file.path.to_lowercase();
        words.iter().all(|word| path.contains(word.as_str()))
    })
}

fn below(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder)
        .is_some_and(|rest| rest.starts_with('/'))
}

fn relative<'a>(path: &'a str, folder: &str) -> &'a str {
    if folder.is_empty() {
        return path;
    }
    path.strip_prefix(folder)
        .and_then(|rest| rest.strip_prefix('/'))
        .unwrap_or(path)
}

pub(super) fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

#[cfg(test)]
#[path = "../../../../../tests/frontend/app/src/modpacks/export/selection.rs"]
mod tests;
