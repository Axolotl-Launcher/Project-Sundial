// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::AccountPaths;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::TempDir;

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
        if !crate::is_real_directory(&fs::symlink_metadata(&root)?) {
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
        let bytes = bounded(source, 64 * 1024 * 1024)?;
        if hex::encode(Sha256::digest(&bytes)) != expected {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let dir = tempfile::Builder::new()
            .prefix("session-")
            .tempdir_in(&self.root)?;
        let executable = dir.path().join(if cfg!(windows) {
            "room-helper.exe"
        } else {
            "room-helper"
        });
        let mut file = File::create_new(&executable)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        Ok(HelperFiles { dir, executable })
    }
}

pub struct HelperFiles {
    dir: TempDir,
    executable: PathBuf,
}
impl HelperFiles {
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
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > max {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}
