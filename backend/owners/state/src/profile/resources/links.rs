// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Link-aware directory traversal for the local resource inventory.

use std::{fs, io, path::Path};

use axlauncher_storage::{LinkKind, ShareLinkPolicy};

use super::is_link;

pub(super) fn visit_link(
    item: fs::DirEntry,
    policy: &ShareLinkPolicy,
    entry: &mut impl FnMut(fs::DirEntry, fs::Metadata) -> io::Result<()>,
) -> io::Result<()> {
    match managed_file_metadata(&item.path(), policy) {
        Ok(Some(target)) => entry(item, target),
        // A link removed since the scan read its metadata is simply gone.
        Ok(None) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

pub(super) fn metadata_for(
    path: &Path,
    policy: &ShareLinkPolicy,
) -> io::Result<Option<fs::Metadata>> {
    let metadata = fs::symlink_metadata(path)?;
    if !is_link(&metadata) {
        return Ok(Some(metadata));
    }
    match managed_file_metadata(path, policy) {
        Ok(Some(metadata)) => Ok(Some(metadata)),
        Ok(None) => Ok(None),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn managed_file_metadata(
    path: &Path,
    policy: &ShareLinkPolicy,
) -> io::Result<Option<fs::Metadata>> {
    if policy.classify(path)? != LinkKind::Managed {
        return Ok(None);
    }
    match fs::metadata(path) {
        Ok(metadata) => Ok(metadata.is_file().then_some(metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}
