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

const TERRACOTTA: &str = "terracotta/terracotta.exe";
const SAKURA: &str = "sakurafrp/frpc.exe";

const MAX_HELPER: usize = 64 * 1024 * 1024;
const MAX_CERTIFICATE: usize = 64 * 1024;
const RUNTIME_DLL: &str = "VCRUNTIME140.DLL";

fn client_root(installation: &DataDir) -> PathBuf {
    installation
        .path(DataPath::DefaultWorkspace)
        .join("multiplayer")
}

/// Verified helper images are cached separately from user leases and session files.
pub struct HelperCache {
    data: DataDir,
    executable: PathBuf,
    digest: String,
}

impl HelperCache {
    pub fn terracotta(data: &DataDir, program: &str, runtime: &str) -> io::Result<(Self, Self)> {
        let paths = AccountPaths::for_data(data)?.room_paths()?;
        let path = client_root(&paths.installation).join(TERRACOTTA);
        let runtime = Self::installed(data, path.with_file_name(RUNTIME_DLL), runtime)?;
        let program = Self::installed(data, path, program)?;
        Ok((program, runtime))
    }

    pub fn sakura(data: &DataDir, digest: &str) -> io::Result<Self> {
        let paths = AccountPaths::for_data(data)?.room_paths()?;
        Self::installed(data, client_root(&paths.installation).join(SAKURA), digest)
    }

    fn installed(data: &DataDir, path: PathBuf, digest: &str) -> io::Result<Self> {
        if digest.len() != 64
            || !digest
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let entry = Self {
            data: data.clone(),
            executable: path,
            digest: digest.into(),
        };
        if !entry.executable.try_exists()?
            && let Some(bytes) = previous_image(data, digest)?
        {
            entry.publish(&bytes)?;
        }
        Ok(entry)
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
        let result = directories(&self.executable, false)
            .and_then(|()| read_helper(&self.executable, &self.digest));
        Ok(verified_image(result)?.is_some())
    }

    pub fn publish(&self, bytes: &[u8]) -> io::Result<()> {
        verify_helper(bytes, &self.digest)?;
        let paths = AccountPaths::for_data(&self.data)?.room_paths()?;
        let _workspace = crate::relocation::lock_clients(&paths.installation)?;
        directories(&self.executable, true)?;
        let mut staged = AtomicFile::new(&self.executable)?;
        staged.file().write_all(bytes)?;
        directories(&self.executable, false)?;
        optional_file(&self.executable)?;
        staged.commit(&self.executable)
    }
}

fn directories(executable: &Path, create: bool) -> io::Result<()> {
    let provider = executable.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let multiplayer = provider.parent().ok_or(io::ErrorKind::InvalidInput)?;
    cache_directory(
        multiplayer.parent().ok_or(io::ErrorKind::InvalidInput)?,
        create,
    )?;
    cache_directory(multiplayer, create)?;
    cache_directory(provider, create)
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

fn previous_image(data: &DataDir, digest: &str) -> io::Result<Option<Vec<u8>>> {
    let cache = data.path(DataPath::Cache);
    let dir = cache.join("room-helpers");
    let result = cache_directory(cache, false)
        .and_then(|()| cache_directory(&dir, false))
        .and_then(|()| read_helper(&dir.join(digest), digest));
    verified_image(result)
}

fn verified_image(result: io::Result<Vec<u8>>) -> io::Result<Option<Vec<u8>>> {
    match result {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::InvalidData
            ) =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

fn install(source: &Path, destination: &Path, expected: &str) -> io::Result<()> {
    let bytes = read_helper(source, expected)?;
    if source == destination {
        return Ok(());
    }
    if verified_image(read_helper(destination, expected))?.is_some() {
        return Ok(());
    }
    let mut staged = AtomicFile::new(destination)?;
    staged.file().write_all(&bytes)?;
    optional_file(destination)?;
    staged.commit(destination)
}

pub struct Lease {
    _file: File,
    _workspace: File,
    root: PathBuf,
    program: PathBuf,
}

impl Lease {
    pub fn sakura(paths: &AccountPaths) -> io::Result<Self> {
        Self::claim(paths, "sakura.lock", SAKURA)
    }
    pub fn terracotta(paths: &AccountPaths) -> io::Result<Self> {
        Self::claim(paths, "terracotta.lock", TERRACOTTA)
    }
    fn claim(paths: &AccountPaths, name: &str, program: &str) -> io::Result<Self> {
        let paths = paths.room_paths()?;
        let root = &paths.sessions;
        fs::create_dir_all(root)?;
        if !is_real_directory(&fs::symlink_metadata(root)?) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(root, fs::Permissions::from_mode(0o700))?;
        }
        let file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join(name))?;
        file.try_lock().map_err(io::Error::from)?;
        Ok(Self {
            _file: file,
            _workspace: crate::relocation::lock_clients(&paths.installation)?,
            program: client_root(&paths.installation).join(program),
            root: paths.sessions,
        })
    }

    fn journal(&self) -> PathBuf {
        self.root.join("sakura.json")
    }
    pub fn pending(paths: &AccountPaths) -> io::Result<bool> {
        paths
            .room_paths()?
            .sessions
            .join("sakura.json")
            .try_exists()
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
        directories(&self.program, true)?;
        install(source, &self.program, expected)?;
        Ok(HelperFiles {
            dir,
            executable: self.program.clone(),
        })
    }
}

pub struct HelperFiles {
    dir: TempDir,
    executable: PathBuf,
}
impl HelperFiles {
    pub fn stage_runtime(&self, source: Option<&Path>, hash: &str) -> io::Result<()> {
        let dll = self.executable.with_file_name(RUNTIME_DLL);
        if let Some(runtime) = source {
            install(runtime, &dll, hash)?;
        } else if optional_file(&dll)? {
            read_helper(&dll, hash)?;
        }
        Ok(())
    }

    #[cfg(windows)]
    pub fn prepare_easytier(&self, pid: u32, images: &[(u64, &str); 3]) -> io::Result<bool> {
        let Some(source) = extracted(self.directory(), pid)? else {
            return Ok(false);
        };
        if !complete(&source, images)? {
            return Ok(false);
        }
        let target = self.executable.with_file_name("easytier");
        cache_directory(&target, true)?;
        for (name, &(_, hash)) in NAMES.into_iter().zip(images) {
            install(&source.join(name), &target.join(name), hash)?;
        }
        // The unmodified helper launches through its per-process extraction directory.
        // Resolve that directory to the same NTFS image paths before starting a room.
        let extracted = tempfile::tempdir_in(self.directory())?;
        fs::rename(&source, extracted.path().join("unpacked"))?;
        junction::create(&target, &source)?;
        if fs::canonicalize(&source)? != fs::canonicalize(target)? {
            return Err(io::ErrorKind::InvalidData.into());
        }
        extracted.close()?;
        Ok(true)
    }

    pub fn adjacent_runtime(executable: &Path, expected: &str) -> io::Result<Option<PathBuf>> {
        let path = executable.with_file_name(RUNTIME_DLL);
        match read_helper(&path, expected) {
            Ok(_) => Ok(Some(path)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub fn executable(&self) -> &Path {
        &self.executable
    }
    pub fn directory(&self) -> &Path {
        self.dir.path()
    }
    pub fn sakura_certificate(&self, host: &str) -> io::Result<Option<Vec<u8>>> {
        let valid =
            |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        if host.len() > 247 || !host.contains('.') || !host.split('.').all(valid) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        cache_directory(self.directory(), false)?;
        let cert = self.directory().join(format!("{host}.crt"));
        match bounded(&cert, MAX_CERTIFICATE) {
            Ok(pem) => Ok(Some(pem)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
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

#[cfg(windows)]
const NAMES: [&str; 3] = ["easytier-core.exe", "easytier-cli.exe", "Packet.dll"];

#[cfg(windows)]
fn complete(dir: &Path, images: &[(u64, &str); 3]) -> io::Result<bool> {
    for (name, &(size, _)) in NAMES.into_iter().zip(images) {
        let image = dir.join(name);
        if !optional_file(&image)? || image.symlink_metadata()?.len() != size {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(windows)]
fn extracted(session: &Path, pid: u32) -> io::Result<Option<PathBuf>> {
    let root = session.join("terracotta");
    if !root.try_exists()? {
        return Ok(None);
    }
    cache_directory(&root, false)?;
    let suffix = format!("-{pid}");
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if !entry.file_name().to_string_lossy().ends_with(&suffix) {
            continue;
        }
        cache_directory(&entry.path(), false)?;
        let dir = entry.path().join("embedded-easytier");
        if dir.try_exists()? {
            cache_directory(&dir, false)?;
            return Ok(Some(dir));
        }
    }
    Ok(None)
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
