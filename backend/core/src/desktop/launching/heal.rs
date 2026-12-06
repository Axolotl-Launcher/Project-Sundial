// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Content link repair before a launch is prepared.

use std::path::Path;

use axlauncher_storage::{ManagedFile, ResourceLinker};

use super::LaunchFailure;

pub(super) fn heal_instance_content(
    directory: &Path,
    linker: &ResourceLinker,
) -> Result<(), LaunchFailure> {
    // A damaged inventory is rebuilt by the content scan; a launch needs the
    // files themselves, so each cached hash is an optional repair hint here.
    let cache = match axlauncher_content_index::Cache::read(
        &ManagedFile::InstanceContentCache.path(directory),
    ) {
        Ok(cache) => cache,
        Err(error) => {
            tracing::warn!(
                directory = %directory.display(),
                %error,
                "ignoring an unreadable instance content cache"
            );
            axlauncher_content_index::Cache::default()
        }
    };
    let summary = linker
        .heal_tree(directory, |path| {
            let relative = path.strip_prefix(directory).ok()?;
            let relative = relative.to_string_lossy().replace('\\', "/");
            let entry = axlauncher_content_index::ContentPath::new(relative).ok()?;
            cache.get(&entry)?.sha1.as_ref().map(ToString::to_string)
        })
        .map_err(|error| LaunchFailure::Failed(error.to_string()))?;
    if summary.missing.is_empty() {
        return Ok(());
    }
    Err(LaunchFailure::NeedsInstall(format!(
        "{} managed content link(s) have no local copy. Reinstall the content to restore them. First: {}",
        summary.missing.len(),
        summary
            .missing
            .first()
            .map_or_else(String::new, |path| path.display().to_string())
    )))
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/launching/heal.rs"]
mod tests;
