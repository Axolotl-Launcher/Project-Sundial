// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{fs, io, path::Path};

use crate::{
    DataDir, DataPath, instance_folders::rename_noreplace, is_real_directory,
    workspace_use::workspace_use_dir,
};

fn directory(path: &Path) -> io::Result<bool> {
    match path.symlink_metadata() {
        Ok(meta) if is_real_directory(&meta) => Ok(true),
        Ok(_) => Err(io::ErrorKind::NotADirectory.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn managed(path: &Path) -> io::Result<bool> {
    if !directory(path)? {
        return Ok(false);
    }
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        if !matches!(entry.file_name().to_str(), Some("terracotta" | "sakurafrp"))
            || !directory(&entry.path())?
        {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(super) fn empty_destination(data: &DataDir, path: &Path) -> io::Result<bool> {
    let mut entries = fs::read_dir(path)?;
    let Some(first) = entries.next().transpose()? else {
        return Ok(true);
    };
    Ok(path == data.path(DataPath::DefaultWorkspace)
        && first.file_name() == "multiplayer"
        && entries.next().transpose()?.is_none()
        && managed(&first.path())?)
}

fn restore(default: &Path, parked: &Path) -> io::Result<()> {
    if !directory(default)? {
        fs::create_dir(default)?;
    }
    rename_noreplace(parked, &default.join("multiplayer"))
}

pub(crate) fn lock_clients(data: &DataDir) -> io::Result<fs::File> {
    let lock = crate::lock_workspace(data, crate::WorkspaceAccess::Shared)?;
    let parked = workspace_use_dir(data).join("multiplayer");
    // The previous process may have exited between committing locations and restoring clients.
    if managed(&parked)? {
        restore(data.path(DataPath::DefaultWorkspace), &parked)?;
    }
    Ok(lock)
}

fn prepare_retry(from: &Path, to: &Path) -> io::Result<()> {
    let receipt = super::checkpoint::MoveCheckpoint::new(from, to).marker(to);
    if receipt.try_exists()?
        && fs::read(receipt)? == b"renamed"
        && fs::read_dir(from)?.next().transpose()?.is_none()
    {
        fs::remove_dir(from)?;
    }
    Ok(())
}

/// Keep installed clients outside both the move and its cleanup under the workspace lock.
pub fn preserve_room_clients<T, E: From<io::Error>>(
    data: &DataDir,
    from: &Path,
    to: &Path,
    operation: impl FnOnce() -> Result<T, E>,
) -> Result<T, E> {
    let default = data.path(DataPath::DefaultWorkspace);
    if default != from && default != to {
        return operation();
    }
    let root = default.join("multiplayer");
    let parked = workspace_use_dir(data).join("multiplayer");
    let installed = directory(default)? && managed(&root)?;
    if !installed && !managed(&parked)? {
        return operation();
    }
    if default == to && from.join("multiplayer").try_exists()? {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "The incoming workspace contains a multiplayer directory.",
        )
        .into());
    }
    if installed {
        rename_noreplace(&root, &parked)?;
    }
    let result = if installed && default == from {
        prepare_retry(from, to)
            .map_err(E::from)
            .and_then(|()| operation())
    } else {
        operation()
    };
    restore(default, &parked)?;
    result
}
