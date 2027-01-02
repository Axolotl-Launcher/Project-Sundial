// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#[cfg(test)]
#[path = "../../../../tests/support/marked_child.rs"]
mod marked_child;

use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

mod atomic_file;
#[path = "atomic_file/fonts.rs"]
mod fonts;
pub use atomic_file::AtomicFile;
pub use atomic_file::partial::{
    PartialIdentity, PartialPolicy, ResumableStage, sweep_partial_downloads,
};
pub use fonts::{FontFaces, cached_fonts};
#[path = "atomic_file/lab_minecraft.rs"]
mod lab_minecraft;
pub use lab_minecraft::{LabMinecraft, cached_lab_minecraft};
mod credentials;
pub use credentials::{
    CURSEFORGE_API_KEY, SystemCredentials, inherits_child_environment, sanitize_child_environment,
};
mod account_paths;
#[path = "atomic_file/records.rs"]
mod records;
pub use account_paths::protocol;
pub use records::lock_history;
#[path = "account_paths/rooms.rs"]
pub mod rooms;
pub use account_paths::{AccountPaths, AccountSource};
mod folders;
pub use folders::launcher_paths;
pub use folders::{
    FolderRemoval, is_real_directory, move_file, open_folder, recycle_file, recycle_folder,
    remove_file_permanently, remove_folder,
};
mod instance_files;
mod instance_folders;
pub use instance_files::{
    DiagnosticDirectory, InstanceFileBlocker, InstanceFiles, InstanceTree, TreeFile,
};
mod game_marker;
mod relocation;
pub use game_marker::{GameMarker, helper_parent, process_start, workspace_games_running};
mod workspace_use;
pub use instance_folders::{
    InstanceFolderSnapshot, MinecraftStaging, copy_instance_entries, copy_instance_folder,
    instance_move_is_active, is_reserved_instance_directory, move_instance_folder,
    reserve_instance_move, stage_instance,
};
pub use relocation::{
    RelocationOutcome, RelocationPhase, RelocationProgress, WorkspaceDestination,
    check_workspace_destination_writable, cleanup_relocated_tree, finish_relocation_receipt,
    prepare_workspace, preserve_room_clients, relocate_tree, workspace_destination,
    workspace_move_published,
};
pub use workspace_use::{WorkspaceAccess, lock_workspace};

pub fn open_for_read(path: &Path) -> io::Result<fs::File> {
    fs::File::open(path)
}

// no-trace: streaming verification runs inside the caller's drop inspection or staging span.
pub fn copy_selected_bytes(
    source: impl io::Read,
    mut output: impl io::Write,
    size: u64,
    cancelled: impl Fn() -> bool,
) -> io::Result<[u8; 32]> {
    use sha2::{Digest, Sha256};
    use std::io::BufRead;
    let mut input = io::BufReader::new(source.take(size));
    let mut digest = Sha256::new();
    while input.get_ref().limit() > 0 {
        if cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let bytes = match input.fill_buf() {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if bytes.is_empty() {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        output.write_all(bytes)?;
        digest.update(bytes);
        let count = bytes.len();
        input.consume(count);
    }
    Ok(digest.finalize().into())
}

// no-trace: the drop inspection and staging spans cover file opens without recording paths.
pub fn open_selected_file(path: &Path) -> io::Result<fs::File> {
    folders::require_file(path)?;
    let file = open_for_read(path)?;
    if !folders::regular(&file.metadata()?) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(file)
}

pub fn folder_entry_names(folder: &Path) -> io::Result<impl Iterator<Item = io::Result<OsString>>> {
    Ok(fs::read_dir(folder)?.map(|entry| entry.map(|entry| entry.file_name())))
}

pub fn remove_database_files(path: &Path) -> io::Result<()> {
    for suffix in ["-wal", "-shm", "-journal", ""] {
        let mut file = path.as_os_str().to_owned();
        file.push(suffix);
        match fs::remove_file(file) {
            Ok(()) => (),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

mod console_log;
pub fn user_directory() -> io::Result<PathBuf> {
    let directory = dirs::download_dir()
        .or_else(dirs::document_dir)
        .or_else(dirs::home_dir)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "Cannot determine the system home directory.",
            )
        })?;
    std::path::absolute(directory)
}

pub use console_log::open_instance_console_log;

pub use axlauncher_storage_layout::{
    AssetPath, ContentWriterLock, DataDir, DataPath, Directory, DirectoryDocument, Document,
    FileLock, GameAccess, GameDir, GameLayout, InstanceArt, LockError, ManagedFile, RunMode,
    ScratchSpace, VersionPath,
};
mod java_paths;
#[cfg(windows)]
pub use java_paths::WindowsJavaPaths;
pub use java_paths::java_search_roots;
mod host_identity;
mod memory;
pub use axlauncher_storage_layout::processor_marker;
pub use host_identity::{HostIdentity, host_identity, os_version, processor_name};
pub use memory::PhysicalMemory;
mod worker_library;
pub use worker_library::WorkerLibrary;

pub fn new_download_debug_batch(data: &DataDir) -> io::Result<PathBuf> {
    let batches = data.path(DataPath::Cache).join("download-debug-batches");
    fs::create_dir_all(&batches)?;
    tempfile::Builder::new()
        .prefix("batch-")
        .tempdir_in(batches)
        .map(tempfile::TempDir::keep)
}

pub fn canonical_game_path(path: &Path) -> io::Result<PathBuf> {
    dunce::canonicalize(path)
}

pub use axlauncher_storage_layout::{portable::rebase, startup::launcher_executable};

// no-trace: storage write entry already carries its own info span and commit logs.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let started = std::time::Instant::now();
    let _span = tracing::info_span!("storage.write_atomic", bytes = bytes.len()).entered();
    path.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "path has no parent directory")
    })?;
    let result = AtomicFile::new(path).and_then(|mut staged| {
        staged.file().write_all(bytes)?;
        staged.commit_durable(path)
    });
    match &result {
        Ok(()) => tracing::info!(
            outcome = "success",
            duration_us = started.elapsed().as_micros() as u64,
            "atomic write committed"
        ),
        Err(_) => tracing::warn!(
            outcome = "failure",
            duration_us = started.elapsed().as_micros() as u64,
            "atomic write failed"
        ),
    }
    result
}

#[cfg(test)]
#[path = "../../../../tests/backend/owners/storage/src/lib.rs"]
mod tests;
