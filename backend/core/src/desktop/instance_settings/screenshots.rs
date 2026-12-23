// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The screenshot center shares the single-instance browser's file policy.

use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

use axlauncher_event::EventScope;
use axlauncher_scheduler_backend::Reply;
use axlauncher_state::profile::ContentFileStamp;
use axlauncher_storage::AtomicFile;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use super::{
    BrowseError, BrowserItem, DesktopEvents, FolderLocation, Instance, InstanceFolder,
    browser::query,
};
use crate::desktop::{
    data::DataRoot,
    instance_model::InstanceRoot,
    instance_pipeline::{InstanceCommandError, edit_error, submit},
    instance_queries::artwork,
};

#[derive(Default)]
#[non_exhaustive]
pub struct Gallery {
    pub screenshots: Vec<Screenshot>,
    pub skipped: Vec<String>,
}

/// Several non-isolated Minecraft versions may share one physical screenshot.
#[derive(Clone)]
pub struct Screenshot {
    source: Arc<Source>,
    item: BrowserItem,
}

struct Source {
    owner: Instance,
    aliases: Vec<Instance>,
    key: String,
}

impl Source {
    fn new(owner: Instance) -> Self {
        let location = owner.location();
        let key = match location.registered_root() {
            Some(root) if location.working_directory() == root.path() => {
                format!("shared:{}", root.id())
            }
            _ => owner.preference_key(),
        };
        Self {
            owner,
            aliases: Vec::new(),
            key,
        }
    }
}

pub fn scan(events: &DesktopEvents, instances: Vec<Instance>) -> Reply<Gallery, BrowseError> {
    query(events, move || Ok(collect(instances)))
}

fn collect(instances: Vec<Instance>) -> Gallery {
    let mut folders = BTreeMap::new();
    for instance in instances {
        let path = instance.location().working_directory().to_owned();
        match folders.entry(path) {
            std::collections::btree_map::Entry::Occupied(mut entry) => {
                let source: &mut Source = entry.get_mut();
                source.aliases.push(instance);
            }
            std::collections::btree_map::Entry::Vacant(entry) => {
                entry.insert(Source::new(instance));
            }
        }
    }
    let mut gallery = Gallery::default();
    for source in folders.into_values() {
        let folder = FolderLocation::new(&source.owner, InstanceFolder::Screenshots);
        match folder.entries() {
            Ok(items) => {
                let source = Arc::new(source);
                gallery
                    .screenshots
                    .extend(items.into_iter().map(|item| Screenshot {
                        source: Arc::clone(&source),
                        item,
                    }));
            }
            Err(error) => {
                tracing::warn!(%error, "Could not read instance screenshots");
                gallery.skipped.push(source.owner.name().to_owned());
                gallery
                    .skipped
                    .extend(source.aliases.iter().map(|alias| alias.name().to_owned()));
            }
        }
    }
    gallery
}

#[non_exhaustive]
pub struct Picture {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

impl Screenshot {
    pub fn instances(&self) -> impl Iterator<Item = &Instance> {
        std::iter::once(&self.source.owner).chain(&self.source.aliases)
    }

    pub fn instance(&self) -> &Instance {
        &self.source.owner
    }

    pub fn key(&self) -> String {
        format!("{}/{}", self.source.key, self.name())
    }

    pub fn name(&self) -> &str {
        self.item.name()
    }

    pub fn path(&self) -> PathBuf {
        self.item.path()
    }

    pub fn modified(&self) -> Option<SystemTime> {
        self.item.modified_time()
    }

    pub fn size(&self) -> Option<u64> {
        self.item.size()
    }

    /// Matches a previous scan only when both snapshots carry a complete file stamp.
    pub fn same_capture(&self, previous: &Self) -> bool {
        self.source.key == previous.source.key
            && self.name() == previous.name()
            && self.modified().is_some()
            && self.modified() == previous.modified()
            && self.size().is_some()
            && self.size() == previous.size()
    }

    pub fn thumbnail(&self, events: &DesktopEvents) -> Reply<Vec<u8>, BrowseError> {
        let shot = self.clone();
        query(events, move || shot.thumbnail_png())
    }

    fn thumbnail_png(&self) -> io::Result<Vec<u8>> {
        let image = artwork::decode(&self.image_bytes()?, false)?;
        if image.width() > 640 || image.height() > 360 {
            return artwork::encode(image.thumbnail(640, 360));
        }
        artwork::encode(image)
    }

    pub fn load(&self, events: &DesktopEvents) -> Reply<Picture, BrowseError> {
        let shot = self.clone();
        query(events, move || shot.picture())
    }

    fn image_bytes(&self) -> io::Result<Vec<u8>> {
        const MAX_BYTES: u64 = 64 * 1024 * 1024;
        let mut bytes = Vec::new();
        let mut file = self.open()?;
        file.by_ref().take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
        self.verify(&file)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        Ok(bytes)
    }

    fn picture(&self) -> io::Result<Picture> {
        let bytes = self.image_bytes()?;
        let image = artwork::decode(&bytes, false)?;
        let (width, height) = (image.width(), image.height());
        let png = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            bytes
        } else {
            artwork::encode(image)?
        };
        Ok(Picture { png, width, height })
    }

    fn open(&self) -> io::Result<File> {
        let file = self.item.open_file()?;
        self.verify(&file)?;
        Ok(file)
    }

    fn verify(&self, file: &File) -> io::Result<()> {
        let metadata = file.metadata()?;
        if Some(metadata.len()) != self.item.size() || metadata.modified().ok() != self.modified() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    }

    /// Reacquire the instance writer and check the file stamp after confirmation.
    pub fn recycle(
        &self,
        events: &DesktopEvents,
        data: DataRoot,
    ) -> Reply<(), InstanceCommandError> {
        let shot = self.clone();
        let root = self
            .instance()
            .location()
            .registered_root()
            .cloned()
            .map_or(InstanceRoot::Workspace, InstanceRoot::Minecraft);
        submit(events, root.scope(&data, events), move || {
            shot.recycle_checked(&data)
        })
    }

    fn recycle_checked(&self, data: &DataRoot) -> Result<(), InstanceCommandError> {
        let target = self
            .instance()
            .content_instance()
            .ok_or_else(|| edit_error(io::ErrorKind::InvalidInput))?;
        let files = target.files(&data.0).map_err(edit_error)?;
        let stamp = ContentFileStamp {
            size: self
                .item
                .size()
                .ok_or_else(|| edit_error(io::ErrorKind::InvalidData))?,
            modified: self
                .modified()
                .ok_or_else(|| edit_error(io::ErrorKind::InvalidData))?,
        };
        self.open().map_err(edit_error)?;
        files
            .recycle_screenshot(self.name(), stamp)
            .map_err(edit_error)
    }
}

pub fn export(
    events: &DesktopEvents,
    shots: Vec<Screenshot>,
    destination: PathBuf,
) -> Reply<(), InstanceCommandError> {
    submit(events, EventScope::System, move || {
        write_archive(&shots, &destination).map_err(|error| match error.kind() {
            io::ErrorKind::AlreadyExists => InstanceCommandError::DestinationExists,
            _ => edit_error(error),
        })
    })
}

fn write_archive(shots: &[Screenshot], destination: &Path) -> io::Result<()> {
    if shots.is_empty() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // Fail fast, but still commit atomically without replacing a racing writer.
    if destination.try_exists()? {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let mut staging = AtomicFile::new(destination)?;
    let mut zip = ZipWriter::new(staging.file());
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (index, shot) in shots.iter().enumerate() {
        let mut file = shot.open()?;
        let size = file.metadata()?.len();
        // The same vanilla timestamp can occur in several instances.
        let name = format!("{:04}-{}", index + 1, shot.name());
        zip.start_file(name, options).map_err(io::Error::other)?;
        if io::copy(&mut file.by_ref().take(size), &mut zip)? != size {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        shot.verify(&file)?;
    }
    zip.finish().map_err(io::Error::other)?;
    staging.commit_new(destination)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/instance_settings/screenshots.rs"]
mod tests;
