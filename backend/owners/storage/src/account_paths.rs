// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

mod device_user;
pub mod protocol;
use crate::{AtomicFile, DataDir, RunMode};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use uuid::Uuid;

#[derive(Clone)]
pub struct AccountPaths {
    settings: PathBuf,
    data: PathBuf,
    installed: PathBuf,
    active: PathBuf,
    mode: RunMode,
}

pub(crate) struct RoomPaths {
    pub sessions: PathBuf,
    pub installation: DataDir,
}

fn installed_root() -> io::Result<PathBuf> {
    dirs::data_local_dir()
        .filter(|p| p.is_absolute())
        .map(|p| p.join("AXLauncher"))
        .ok_or_else(|| io::Error::other("Cannot locate your local application data directory."))
}

impl AccountPaths {
    fn current() -> io::Result<Self> {
        let installed = installed_root()?;
        #[cfg(target_os = "linux")]
        let root = dirs::config_dir()
            .filter(|p| p.is_absolute())
            .ok_or_else(|| io::Error::other("Cannot locate your user configuration directory."))?
            .join("AXLauncher");
        #[cfg(not(target_os = "linux"))]
        let root = installed.clone();
        Ok(Self {
            settings: root.join("settings"),
            data: root.join("data"),
            active: installed.clone(),
            installed,
            mode: RunMode::Installed,
        })
    }

    pub fn context() -> io::Result<DataDir> {
        Self::current()?.installed_data()
    }
    // no-trace: Resolves account paths for the caller without accessing account records.
    pub fn for_data(data: &DataDir) -> io::Result<Self> {
        let mut paths = if let Some(home) = data.account_home() {
            Self {
                settings: home.join("settings"),
                data: home.join("data"),
                installed: home.to_owned(),
                active: home.to_owned(),
                mode: data.mode(),
            }
        } else {
            Self::current()?
        };
        paths.active = data.identity().to_owned();
        paths.mode = data.mode();
        Ok(paths)
    }

    pub(crate) fn room_paths(&self) -> io::Result<RoomPaths> {
        Ok(RoomPaths {
            sessions: self.settings.join("rooms"),
            installation: self.installed_data()?,
        })
    }
    fn installed_data(&self) -> io::Result<DataDir> {
        DataDir::isolated(&self.installed)
    }
    // no-trace: Constructs the account document path without I/O.
    pub fn document(&self) -> PathBuf {
        self.data.join("accounts.json")
    }
    // no-trace: Constructs the account recovery path without I/O.
    pub fn journal(&self) -> PathBuf {
        self.data.join("accounts.recovery.json")
    }

    // no-trace: The account transaction owns the lock and any first-use file relocation.
    pub fn lock(&self) -> io::Result<File> {
        crate::records::ensure_directory(&self.data)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&self.data, fs::Permissions::from_mode(0o700))?;
        }
        let guard = lock_file(&self.data.join("accounts.lock"))?;
        if !crate::folders::optional_file(&self.document())? {
            self.adopt_records()?;
        }
        Ok(guard)
    }

    fn adopt_records(&self) -> io::Result<()> {
        if !self.settings.try_exists()? {
            return Ok(());
        }
        if !crate::is_real_directory(&self.settings.symlink_metadata()?) {
            return Err(io::ErrorKind::NotADirectory.into());
        }
        let names = [
            "accounts.pre-v5.json",
            "accounts.recovery.json",
            "accounts.json",
        ];
        let mut found = false;
        for name in names {
            found |= crate::folders::optional_file(&self.settings.join(name))?;
        }
        if !found {
            return Ok(());
        }
        let _guard = lock_file(&self.settings.join("accounts.lock"))?;
        for name in names {
            crate::records::move_record(&self.settings.join(name), &self.data.join(name))?;
        }
        Ok(())
    }

    // no-trace: The enclosing account refresh owns this per-record file lock.
    pub fn lock_refresh(&self, record: Uuid) -> io::Result<File> {
        lock_file(&self.data.join(format!("refresh-{record}.lock")))
    }

    // no-trace: Enumerates candidate paths without opening any account source.
    pub fn sources(&self) -> Vec<AccountSource> {
        let installed = AccountSource::installed(&self.installed, &self.settings, &self.data);
        if self.active == self.installed || self.active.join("data") == self.data {
            return vec![installed];
        }
        let active = AccountSource::at(&self.active, self.mode, false);
        let records = AccountSource::records(&self.active, self.mode);
        vec![installed, active, records]
    }

    // no-trace: The account upgrade operation covers the protected pre-upgrade backup.
    pub fn backup(&self, bytes: &[u8]) -> io::Result<()> {
        let path = self.data.join("accounts.pre-v5.json");
        if path.try_exists()? {
            return verify_backup(&path, bytes);
        }
        let mut file = AtomicFile::new(&path)?;
        file.file().write_all(bytes)?;
        file.file().sync_all()?;
        file.commit_new(&path)
    }
}

fn verify_backup(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if fs::read(path)? != bytes {
        return Err(io::Error::other(
            "Keep a separate copy of accounts.pre-v5.json before retrying the upgrade.",
        ));
    }
    Ok(())
}

fn lock_file(path: &Path) -> io::Result<File> {
    let mut options = File::options();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    file.lock()?;
    Ok(file)
}

pub struct AccountSource {
    root: PathBuf,
    mode: RunMode,
    path: PathBuf,
    installed: bool,
}

impl AccountSource {
    fn installed(root: &Path, settings: &Path, data: &Path) -> Self {
        let mut source = Self::at(root, RunMode::Installed, true);
        if source.path == settings.join("accounts.json") {
            source.path = data.join("accounts.json");
        }
        source
    }

    fn records(root: &Path, mode: RunMode) -> Self {
        Self {
            path: root.join("data/accounts.json"),
            ..Self::at(root, mode, false)
        }
    }

    fn at(root: &Path, mode: RunMode, installed: bool) -> Self {
        Self {
            root: root.to_owned(),
            mode,
            path: root.join("settings/accounts.json"),
            installed,
        }
    }

    pub fn selected(path: &Path) -> io::Result<Self> {
        let root = path
            .parent()
            .and_then(Path::parent)
            .ok_or_else(|| io::Error::other("Choose an old accounts.json file."))?;
        Ok(Self {
            path: path.to_owned(),
            ..Self::at(root, RunMode::Isolated, false)
        })
    }

    pub fn is_installed(&self) -> bool {
        self.installed
    }
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn read(&self) -> io::Result<Vec<u8>> {
        let meta = fs::symlink_metadata(&self.path)?;
        if !meta.is_file() {
            return Err(io::Error::other("Choose a regular accounts file."));
        }
        let mut bytes = Vec::new();
        const MAX: u64 = 64 * 1024 * 1024;
        File::open(&self.path)?
            .take(MAX + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX {
            return Err(io::Error::other("The old account file is too large."));
        }
        Ok(bytes)
    }

    pub fn binding(&self) -> Option<String> {
        let root = if self.mode == RunMode::Portable {
            installed_root().ok()?
        } else {
            self.root.clone()
        };
        device_user::binding(&root, self.installed || self.mode == RunMode::Portable)
    }
}
