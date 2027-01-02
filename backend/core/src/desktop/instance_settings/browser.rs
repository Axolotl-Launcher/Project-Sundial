// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{DIRECTORY_READ, DesktopEvents, DirectoryRead, Instance, InstanceFolder};
use super::{DataRoot, InstanceCommandError, InstanceRoot, edit_error, submit};
use crate::desktop::instance_model::InstanceId;
use axlauncher_event::{EventEnvelope, EventOrigin};
use axlauncher_scheduler_backend::{Reply, SchedulerError};
use axlauncher_state::profile::{self, BrowserEdit};
use axlauncher_storage::{DiagnosticDirectory, ManagedFile};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, thiserror::Error)]
pub enum BrowseError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Schedule(#[from] SchedulerError),
}

#[derive(Clone)]
pub struct FolderLocation {
    instance: InstanceId,
    root: PathBuf,
    section: InstanceFolder,
    relative: PathBuf,
}

#[derive(Clone)]
pub struct BrowserItem {
    location: FolderLocation,
    name: String,
    size: Option<u64>,
    modified: Option<SystemTime>,
    artwork: Option<PathBuf>,
}

impl FolderLocation {
    pub fn new(instance: &Instance, section: InstanceFolder) -> Self {
        Self {
            instance: instance.id(),
            root: instance.location().working_directory().to_owned(),
            section,
            relative: PathBuf::new(),
        }
    }

    pub fn matches(&self, instance: &Instance) -> bool {
        self.instance == instance.id() && self.root == instance.location().working_directory()
    }

    pub fn section(&self) -> InstanceFolder {
        if self.relative.as_os_str().is_empty() {
            self.section
        } else {
            InstanceFolder::Files
        }
    }

    fn directory_path(&self) -> PathBuf {
        let base = match self.section {
            InstanceFolder::Files => return self.relative.clone(),
            InstanceFolder::Schematics => return PathBuf::from(profile::SCHEMATICS_FOLDER),
            InstanceFolder::Worlds => ManagedFile::InstanceSaves,
            InstanceFolder::Screenshots => ManagedFile::InstanceScreenshots,
            InstanceFolder::Logs => ManagedFile::InstanceLogs,
        };
        base.relative_path().join(&self.relative)
    }

    pub fn breadcrumbs(&self, root: &str) -> Vec<(String, Self)> {
        let mut folders = Vec::new();
        let mut cursor = Some(self.clone());
        while let Some(location) = cursor {
            let name = location
                .relative
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(root)
                .to_owned();
            cursor = location.parent();
            folders.push((name, location));
        }
        folders.reverse();
        folders
    }

    pub fn parent(&self) -> Option<Self> {
        let mut parent = self.clone();
        if !parent.relative.pop() {
            return None;
        }
        Some(parent)
    }

    fn directory(&self) -> io::Result<DiagnosticDirectory> {
        DiagnosticDirectory::open(&self.root)?.directory(&self.directory_path())
    }

    fn open(&self) -> io::Result<()> {
        self.directory()?;
        axlauncher_storage::open_folder(&self.root.join(self.directory_path()))
    }

    pub fn show(&self, events: &DesktopEvents) -> Reply<(), BrowseError> {
        let location = self.clone();
        query(events, move || location.open())
    }

    pub fn list(&self, events: &DesktopEvents) -> Reply<Vec<BrowserItem>, BrowseError> {
        let location = self.clone();
        query(events, move || location.entries())
    }

    fn schematics(&self) -> io::Result<Vec<BrowserItem>> {
        let files = profile::scan_kind(&self.root, profile::ResourceKind::Schematic)?;
        Ok(files
            .into_iter()
            .filter(|file| file.enabled == Some(true))
            .filter_map(|file| self.schematic_item(file))
            .collect())
    }

    fn schematic_item(&self, file: profile::Resource) -> Option<BrowserItem> {
        let (_, name) = file.relative_path.split_once('/')?;
        Some(BrowserItem {
            location: self.clone(),
            name: name.to_owned(),
            size: file.size_bytes,
            modified: file.modified,
            artwork: None,
        })
    }

    pub(super) fn entries(&self) -> io::Result<Vec<BrowserItem>> {
        if self.section == InstanceFolder::Schematics {
            return self.schematics();
        }
        let folder = match self.directory() {
            Ok(dir) => dir,
            Err(e)
                if e.kind() == io::ErrorKind::NotFound
                    && self.section() != InstanceFolder::Files =>
            {
                return Ok(Vec::new());
            }
            Err(e) => return Err(e),
        };
        let mut items = Vec::new();
        for (name, size, modified) in folder.children()? {
            let mut item = BrowserItem {
                location: self.clone(),
                name,
                size,
                modified,
                artwork: None,
            };
            items.extend(item.include(&folder).then_some(item));
        }
        items.sort_by_cached_key(BrowserItem::sort_key);
        Ok(items)
    }
}

impl BrowserItem {
    pub fn recycle(
        items: Vec<Self>,
        owner: Instance,
        events: &DesktopEvents,
        data: DataRoot,
    ) -> Reply<(), InstanceCommandError> {
        Self::edit(items, owner, events, data, None)
    }

    pub fn copy_to(
        items: Vec<Self>,
        owner: Instance,
        events: &DesktopEvents,
        data: DataRoot,
        folder: PathBuf,
    ) -> Reply<(), InstanceCommandError> {
        Self::edit(items, owner, events, data, Some(folder))
    }

    fn edit(
        items: Vec<Self>,
        owner: Instance,
        events: &DesktopEvents,
        data: DataRoot,
        folder: Option<PathBuf>,
    ) -> Reply<(), InstanceCommandError> {
        let root = owner
            .location()
            .registered_root()
            .cloned()
            .map_or(InstanceRoot::Workspace, InstanceRoot::Minecraft);
        submit(events, root.scope(&data, events), move || {
            Self::apply_edit(&owner, &data, items, folder.as_deref())
        })
    }

    fn apply_edit(
        owner: &Instance,
        data: &DataRoot,
        items: Vec<Self>,
        folder: Option<&Path>,
    ) -> Result<(), InstanceCommandError> {
        let target = owner
            .content_instance()
            .ok_or_else(|| edit_error(io::ErrorKind::InvalidInput))?;
        let files = target.files(&data.0).map_err(edit_error)?;
        let edit = folder.map_or(
            BrowserEdit::Recycle(owner.location().tree()),
            BrowserEdit::CopyTo,
        );
        if items.iter().any(|item| {
            !item.location.section.supports_file_actions() || !item.location.matches(owner)
        }) {
            return Err(edit_error(io::ErrorKind::InvalidInput));
        }
        for item in &items {
            files
                .check_browser_edit(&item.relative_path(), edit)
                .map_err(|error| edit_error(format!("{}: {error}", item.name)))?;
        }
        for item in items {
            let modified = item
                .modified
                .ok_or_else(|| edit_error(io::ErrorKind::InvalidData))?;
            files
                .edit_browser_entry(&item.relative_path(), item.size, modified, edit)
                .map_err(|error| edit_error(format!("{}: {error}", item.name)))?;
        }
        Ok(())
    }

    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn size(&self) -> Option<u64> {
        self.size
    }
    pub fn path(&self) -> PathBuf {
        self.location.root.join(self.relative_path())
    }

    fn relative_path(&self) -> PathBuf {
        self.location.directory_path().join(&self.name)
    }
    pub fn artwork(&self) -> Option<&Path> {
        self.artwork.as_deref()
    }
    pub(super) fn is_screenshot(&self) -> bool {
        self.location.section() == InstanceFolder::Screenshots
    }

    pub(super) fn modified_time(&self) -> Option<SystemTime> {
        self.modified
    }

    pub(super) fn open_file(&self) -> io::Result<std::fs::File> {
        self.location.directory()?.file(Path::new(&self.name))
    }

    pub fn modified(&self) -> String {
        self.modified
            .and_then(|t| jiff::Timestamp::try_from(t).ok())
            .map(|t| {
                t.to_zoned_datetime(jiff::tz::TimeZone::system())
                    .strftime("%Y-%m-%d %H:%M")
                    .to_string()
            })
            .unwrap_or_else(|| "—".into())
    }
    pub fn enter(&self) -> Option<FolderLocation> {
        if self.size.is_some() {
            return None;
        }
        let mut folder = self.location.clone();
        folder.relative.push(&self.name);
        Some(folder)
    }

    fn sort_key(&self) -> (bool, bool, std::cmp::Reverse<Option<SystemTime>>, String) {
        let date = self
            .modified
            .filter(|_| self.location.section() != InstanceFolder::Files);
        (
            self.size.is_some(),
            !self.is_current_log(),
            std::cmp::Reverse(date),
            self.name.to_lowercase(),
        )
    }

    fn is_current_log(&self) -> bool {
        self.location.section() == InstanceFolder::Logs
            && ManagedFile::InstanceLatestLog.relative_path().file_name()
                == Some(std::ffi::OsStr::new(&self.name))
    }

    fn file_ends_with(&self, suffixes: &[&str]) -> bool {
        let lower = self.name.to_ascii_lowercase();
        self.size.is_some() && suffixes.iter().any(|suffix| lower.ends_with(suffix))
    }

    fn include(&mut self, folder: &DiagnosticDirectory) -> bool {
        match self.location.section() {
            InstanceFolder::Files => true,
            InstanceFolder::Schematics => false,
            InstanceFolder::Worlds => self.world(folder),
            InstanceFolder::Screenshots => {
                self.size.is_some() && axlauncher_state::profile::is_screenshot_name(&self.name)
            }
            InstanceFolder::Logs => self.file_ends_with(&[".log", ".txt", ".log.gz"]),
        }
    }

    fn world(&mut self, folder: &DiagnosticDirectory) -> bool {
        let Ok(world) = folder.directory(Path::new(&self.name)) else {
            return false;
        };
        let Ok(marker) = world.file(&ManagedFile::WorldMarker.relative_path()) else {
            return false;
        };
        self.modified = marker
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .or(self.modified);
        if world.file(&ManagedFile::WorldIcon.relative_path()).is_ok() {
            self.artwork = Some(ManagedFile::WorldIcon.path(&self.path()));
        }
        true
    }

    pub fn log_preview(&self, events: &DesktopEvents) -> Reply<String, BrowseError> {
        let item = self.clone();
        query(events, move || item.read_log())
    }

    fn read_log(&self) -> io::Result<String> {
        if self.location.section != InstanceFolder::Logs {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut file = self.open_file()?;
        if self.name.to_ascii_lowercase().ends_with(".gz") {
            return tail(flate2::read::GzDecoder::new(file));
        }
        let offset = file.metadata()?.len().saturating_sub(PREVIEW_BYTES as u64);
        file.seek(SeekFrom::Start(offset))?;
        tail(file.take(PREVIEW_BYTES as u64))
    }
}

const PREVIEW_BYTES: usize = 256 * 1024;
const MAX_ARCHIVE_BYTES: u64 = 64 * 1024 * 1024;

fn tail(reader: impl Read) -> io::Result<String> {
    let mut reader = reader.take(MAX_ARCHIVE_BYTES + 1);
    let mut chunk = [0u8; 8192];
    let mut bytes = std::collections::VecDeque::with_capacity(PREVIEW_BYTES);
    loop {
        let n = reader.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        if reader.limit() == 0 {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        bytes.drain(..(bytes.len() + n).saturating_sub(PREVIEW_BYTES));
        bytes.extend(chunk.iter().take(n));
    }
    Ok(String::from_utf8_lossy(bytes.make_contiguous()).into_owned())
}

pub(super) fn query<T: Send + 'static>(
    events: &DesktopEvents,
    read: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> Reply<T, BrowseError> {
    let event = EventEnvelope::new(
        axlauncher_event::EventScope::System,
        EventOrigin::User,
        DirectoryRead(()),
    );
    events.query(event, DIRECTORY_READ, move |_| async move {
        tokio::task::spawn_blocking(read)
            .await
            .map_err(|_| SchedulerError::Interrupted)?
            .map_err(BrowseError::Io)
    })
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/instance_settings/browser.rs"]
mod tests;
