// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Distinct file names for files that share a destination.

use std::collections::HashSet;
use std::io;
use std::path::Path;

use super::VersionFile;

/// Enough numbered candidates for any realistic folder before giving up on a name.
const MAX_ATTEMPTS: usize = 10_000;

/// The catalog name, when it is usable as a single file name on every desktop platform.
pub(super) fn file_name(file: &VersionFile) -> Result<&str, String> {
    file.suggested_name()
        .ok_or_else(|| format!("The file name \"{}\" cannot be used here.", file.name()))
}

/// Reserve existing and newly assigned names using the same case folding on every platform.
#[derive(Default)]
pub(super) struct UniqueNames(HashSet<String>);

impl UniqueNames {
    pub(super) fn in_folder(folder: &Path) -> io::Result<Self> {
        let mut names = Self::default();
        for entry in axlauncher_storage::folder_entry_names(folder)? {
            names.0.extend(entry?.to_str().map(folded));
        }
        Ok(names)
    }

    /// The name itself, else `stem (2).ext`, `stem (3).ext` and so on: the first that neither
    /// this set nor `occupied` has taken.
    pub(super) fn claim(&mut self, name: &str, occupied: impl Fn(&str) -> bool) -> Option<String> {
        let chosen = (1..=MAX_ATTEMPTS)
            .map(|attempt| numbered(name, attempt))
            .find(|candidate| !self.0.contains(&folded(candidate)) && !occupied(candidate))?;
        self.0.insert(folded(&chosen));
        Some(chosen)
    }
}

fn numbered(name: &str, attempt: usize) -> String {
    if attempt == 1 {
        return name.to_owned();
    }
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => format!("{stem} ({attempt}).{extension}"),
        _ => format!("{name} ({attempt})"),
    }
}

fn folded(name: &str) -> String {
    name.to_lowercase()
}
