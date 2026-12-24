// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::folders::{optional_file, require_file};
use crate::{AccountPaths, AtomicFile, DataDir, DataPath, ScratchSpace, is_real_directory};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::TempDir;

const MAX_HELPER: usize = 64 * 1024 * 1024;
const RUNTIME_DLL: &str = "VCRUNTIME140.DLL";

/// Verified helper images are cached separately from user leases and session files.
pub struct HelperCache {
    data: DataDir,
    executable: PathBuf,
    digest: String,
}

impl HelperCache {
    pub fn new(data: &DataDir, digest: &str) -> io::Result<Self> {
        if digest.len() != 64
            || !digest
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(Self {
            data: data.clone(),
            executable: data.path(DataPath::Cache).join("room-helpers").join(digest),
            digest: digest.to_owned(),
        })
    }

    pub fn executable(&self) -> &Path {
        &self.executable
    }

    pub fn scratch(&self) -> io::Result<(TempDir, PathBuf)> {
        let scratch = self.data.scratch(ScratchSpace::Task)?;
        let path = scratch.path().join("package");
        Ok((scratch, path))
    }

    pub fn cached(&self) -> io::Result<bool> {
        let result = self
            .directories(false)
            .and_then(|()| read_helper(&self.executable, &self.digest));
        match result {
            Ok(_) => Ok(true),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::InvalidData
                ) =>
            {
                Ok(false)
            }
            Err(error) => Err(error),
        }
    }

    pub fn publish(&self, bytes: &[u8]) -> io::Result<()> {
        verify_helper(bytes, &self.digest)?;
        self.directories(true)?;
        let mut staged = AtomicFile::new(&self.executable)?;
        staged.file().write_all(bytes)?;
        self.directories(false)?;
        optional_file(&self.executable)?;
        staged.commit(&self.executable)
    }

    fn directories(&self, create: bool) -> io::Result<()> {
        let helpers = self
            .executable
            .parent()
            .ok_or(io::ErrorKind::InvalidInput)?;
        cache_directory(self.data.path(DataPath::Cache), create)?;
        cache_directory(helpers, create)
    }
}

fn cache_directory(dir: &Path, create: bool) -> io::Result<()> {
    if create {
        fs::create_dir_all(dir)?;
    }
    if !is_real_directory(&dir.symlink_metadata()?) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(())
}

fn verify_helper(bytes: &[u8], expected: &str) -> io::Result<()> {
    if bytes.len() > MAX_HELPER || hex::encode(Sha256::digest(bytes)) != expected {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

fn read_helper(path: &Path, expected: &str) -> io::Result<Vec<u8>> {
    let bytes = bounded(path, MAX_HELPER)?;
    verify_helper(&bytes, expected)?;
    Ok(bytes)
}

fn stage_file(source: &Path, expected: &str, destination: &Path) -> io::Result<()> {
    let bytes = read_helper(source, expected)?;
    let mut file = File::create_new(destination)?;
    file.write_all(&bytes)?;
    file.sync_all()
}

pub struct Lease {
    _file: File,
    root: PathBuf,
}

impl Lease {
    pub fn sakura(paths: &AccountPaths) -> io::Result<Self> {
        Self::claim(paths, "sakura.lock")
    }
    pub fn terracotta(paths: &AccountPaths) -> io::Result<Self> {
        Self::claim(paths, "terracotta.lock")
    }
    fn claim(paths: &AccountPaths, name: &str) -> io::Result<Self> {
        let root = paths.room_root();
        fs::create_dir_all(&root)?;
        if !is_real_directory(&fs::symlink_metadata(&root)?) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&root, fs::Permissions::from_mode(0o700))?;
        }
        let file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join(name))?;
        file.try_lock().map_err(io::Error::from)?;
        Ok(Self { _file: file, root })
    }

    fn journal(&self) -> PathBuf {
        self.root.join("sakura.json")
    }
    pub fn pending(paths: &AccountPaths) -> io::Result<bool> {
        paths.room_root().join("sakura.json").try_exists()
    }
    pub fn read(&self) -> io::Result<Option<Vec<u8>>> {
        match bounded(&self.journal(), 8192) {
            Ok(data) => Ok(Some(data)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }
    pub fn save(&self, data: &[u8]) -> io::Result<()> {
        if data.len() > 8192 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        crate::write_atomic(&self.journal(), data)
    }
    pub fn clear(&self) -> io::Result<()> {
        fs::remove_file(self.journal())
    }
    pub fn stage(&self, source: &Path, expected: &str) -> io::Result<HelperFiles> {
        let dir = tempfile::Builder::new()
            .prefix("session-")
            .tempdir_in(&self.root)?;
        let executable = dir.path().join(if cfg!(windows) {
            "room-helper.exe"
        } else {
            "room-helper"
        });
        stage_file(source, expected, &executable)?;
        Ok(HelperFiles { dir, executable })
    }
}

pub struct HelperFiles {
    dir: TempDir,
    executable: PathBuf,
}
impl HelperFiles {
    pub fn adjacent_runtime(executable: &Path, expected: &str) -> io::Result<Option<PathBuf>> {
        let path = executable.with_file_name(RUNTIME_DLL);
        match read_helper(&path, expected) {
            Ok(_) => Ok(Some(path)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub fn stage_runtime(&self, source: &Path, expected: &str) -> io::Result<()> {
        stage_file(source, expected, &self.directory().join(RUNTIME_DLL))
    }
    pub fn executable(&self) -> &Path {
        &self.executable
    }
    pub fn directory(&self) -> &Path {
        self.dir.path()
    }
    pub fn port_file(&self) -> PathBuf {
        self.dir.path().join("port.json")
    }
    pub fn port(&self) -> io::Result<Vec<u8>> {
        bounded(&self.port_file(), 128)
    }
    pub fn other_terracotta() -> io::Result<bool> {
        let path = std::env::temp_dir().join("terracotta/terracotta.lock");
        let mut options = File::options();
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(0);
        }
        let file = match options.read(true).write(true).open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e)
                if e.kind() == io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(32) =>
            {
                return Ok(true);
            }
            Err(e) => return Err(e),
        };
        Ok(file.try_lock().is_err())
    }
}

fn bounded(path: &Path, max: usize) -> io::Result<Vec<u8>> {
    require_file(path)?;
    let mut bytes = Vec::new();
    File::open(path)?
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > max {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/storage/src/account_paths/rooms.rs"]
mod tests;
