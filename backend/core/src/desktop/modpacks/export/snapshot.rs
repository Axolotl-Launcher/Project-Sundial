// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;

use axlauncher_storage::{DataDir, DiagnosticDirectory, TreeFile};

use super::categories::{self, ExportCategory};
use super::identify::{LocalFile, LocalSources};
use super::{ModpackExportError, scan};
use crate::desktop::instance_model::Instance;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModpackExportSnapshot {
    pub groups: Vec<ExportGroup>,
    pub files: Vec<ExportCandidate>,
    pub protected: usize,
    pub skipped: usize,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportGroup {
    pub category: ExportCategory,
    pub entry: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportCandidate {
    pub path: String,
    pub size: u64,
    pub group: usize,
    pub follows_group: bool,
    pub sources: ExportSources,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ExportSources {
    pub modrinth: bool,
    pub curseforge: bool,
}

pub(super) fn read(
    data: &DataDir,
    instance: &Instance,
) -> Result<ModpackExportSnapshot, ModpackExportError> {
    let content = super::workspace(instance)?;
    let tree = DiagnosticDirectory::open(content.directory())
        .and_then(|tree| tree.walk())
        .map_err(|error| ModpackExportError::Preparation(error.to_string()))?;
    let exportable = scan::exportable(tree);
    let mut warnings = Vec::new();
    let sources = sources(data, &content, &exportable.files, &mut warnings);
    let (groups, files) = group(exportable.files, sources);
    Ok(ModpackExportSnapshot {
        groups,
        files,
        protected: exportable.protected,
        skipped: exportable.skipped,
        warnings,
    })
}

fn sources(
    data: &DataDir,
    content: &crate::desktop::content::ContentInstance,
    files: &[TreeFile],
    warnings: &mut Vec<String>,
) -> Vec<ExportSources> {
    let local = match LocalSources::read(data, content) {
        Ok(local) => local,
        Err(error) => {
            warnings.push(format!("The content cache could not be read: {error}"));
            return vec![ExportSources::default(); files.len()];
        }
    };
    let files: Vec<LocalFile<'_>> = files
        .iter()
        .map(|file| LocalFile {
            disk_name: &file.path,
            path: None,
            size: file.size,
            modified: file.modified,
        })
        .collect();
    local
        .identify(&files, warnings)
        .into_iter()
        .map(|identity| ExportSources {
            modrinth: identity
                .as_ref()
                .is_some_and(|known| known.modrinth.is_some()),
            curseforge: identity.is_some_and(|known| known.curseforge.is_some()),
        })
        .collect()
}

fn group(
    files: Vec<TreeFile>,
    sources: Vec<ExportSources>,
) -> (Vec<ExportGroup>, Vec<ExportCandidate>) {
    let classified: Vec<_> = files
        .into_iter()
        .zip(sources)
        .map(|(file, sources)| {
            let (category, follows_group) = categories::classify(&file.path);
            let entry = categories::entry(category, &file.path);
            (file, sources, (category, entry), follows_group)
        })
        .collect();
    let keys: BTreeMap<(ExportCategory, Option<String>), usize> = classified
        .iter()
        .map(|(_, _, key, _)| key.clone())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .enumerate()
        .map(|(index, key)| (key, index))
        .collect();
    let mut groups: Vec<ExportGroup> = Vec::with_capacity(keys.len());
    groups.extend(keys.keys().map(|(category, entry)| ExportGroup {
        category: *category,
        entry: entry.clone(),
    }));
    let candidates = classified
        .into_iter()
        .map(|(file, sources, key, follows_group)| ExportCandidate {
            path: file.path,
            size: file.size,
            group: keys.get(&key).copied().unwrap_or_default(),
            follows_group,
            sources,
        })
        .collect();
    (groups, candidates)
}
