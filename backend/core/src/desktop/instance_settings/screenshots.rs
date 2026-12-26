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
use image::{DynamicImage, ImageDecoder, ImageFormat};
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
        self.item.screenshot_thumbnail(events)
    }

    pub fn load(&self, events: &DesktopEvents) -> Reply<Picture, BrowseError> {
        self.item.screenshot_preview(events)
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
        self.item.open().map_err(edit_error)?;
        files
            .recycle_screenshot(self.name(), stamp)
            .map_err(edit_error)
    }
}

#[path = "screenshots/preview.rs"]
mod preview;

const MAX_BYTES: u64 = 64 * 1024 * 1024;

impl BrowserItem {
    pub fn screenshot_thumbnail(&self, events: &DesktopEvents) -> Reply<Vec<u8>, BrowseError> {
        let shot = self.clone();
        query(events, move || shot.thumbnail_png())
    }

    fn thumbnail_png(&self) -> io::Result<Vec<u8>> {
        let bytes = self.image_bytes()?;
        let (decoder, _) = screenshot_decoder(&bytes)?;
        let image = DynamicImage::from_decoder(decoder).map_err(image_error)?;
        if image.width() > 640 || image.height() > 360 {
            return artwork::encode(image.thumbnail(640, 360));
        }
        artwork::encode(image)
    }

    pub fn screenshot_preview(&self, events: &DesktopEvents) -> Reply<Picture, BrowseError> {
        let shot = self.clone();
        query(events, move || shot.picture())
    }

    fn image_bytes(&self) -> io::Result<Vec<u8>> {
        if !self.is_screenshot() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if self.size().is_some_and(|size| size > MAX_BYTES) {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        let mut bytes = Vec::new();
        let mut file = self.open()?;
        let mut input = file.by_ref().take(MAX_BYTES + 1);
        // Check PNG dimensions before buffering the image data.
        input.by_ref().take(24).read_to_end(&mut bytes)?;
        if let Some(header) = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
            && let [width, height] = header.as_chunks::<4>().0
        {
            artwork::limits()
                .check_dimensions(u32::from_be_bytes(*width), u32::from_be_bytes(*height))
                .map_err(image_error)?;
        }
        input.read_to_end(&mut bytes)?;
        self.verify(&file)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        Ok(bytes)
    }

    fn picture(&self) -> io::Result<Picture> {
        let bytes = self.image_bytes()?;
        let (decoder, is_png) = screenshot_decoder(&bytes)?;
        let (width, height) = decoder.dimensions();
        // GPUI decodes the original PNG for display. Only transcode other formats here.
        let png = if is_png {
            drop(decoder);
            bytes
        } else {
            let image = DynamicImage::from_decoder(decoder).map_err(image_error)?;
            drop(bytes);
            preview::encode_preview(image.into_rgba8(), artwork::MAX_DECODED_BYTES)?
        };
        Ok(Picture { png, width, height })
    }

    fn open(&self) -> io::Result<File> {
        let file = self.open_file()?;
        self.verify(&file)?;
        Ok(file)
    }

    fn verify(&self, file: &File) -> io::Result<()> {
        let metadata = file.metadata()?;
        if Some(metadata.len()) != self.size() || metadata.modified().ok() != self.modified_time() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(())
    }
}

fn screenshot_decoder(bytes: &[u8]) -> io::Result<(impl ImageDecoder + '_, bool)> {
    let reader = artwork::reader(bytes, false)?;
    let is_png = reader.format() == Some(ImageFormat::Png);
    let mut decoder = reader.into_decoder().map_err(image_error)?;
    let (width, height) = decoder.dimensions();
    // Conversion can reuse an RGBA8 frame. Other formats keep both frames alive.
    let mut limits = artwork::limits();
    limits.reserve(bytes.len() as u64).map_err(image_error)?;
    limits.reserve(decoder.total_bytes()).map_err(image_error)?;
    if decoder.color_type() != image::ColorType::Rgba8 {
        limits
            .reserve(u64::from(width) * u64::from(height) * 4)
            .map_err(image_error)?;
    }
    decoder.set_limits(limits).map_err(image_error)?;
    Ok((decoder, is_png))
}

fn image_error(error: image::ImageError) -> io::Error {
    let kind = match error {
        image::ImageError::Limits(_) => io::ErrorKind::FileTooLarge,
        _ => io::ErrorKind::InvalidData,
    };
    io::Error::new(kind, error)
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
        let mut file = shot.item.open()?;
        let size = file.metadata()?.len();
        // The same vanilla timestamp can occur in several instances.
        let name = format!("{:04}-{}", index + 1, shot.name());
        zip.start_file(name, options).map_err(io::Error::other)?;
        if io::copy(&mut file.by_ref().take(size), &mut zip)? != size {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        shot.item.verify(&file)?;
    }
    zip.finish().map_err(io::Error::other)?;
    staging.commit_new(destination)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/instance_settings/screenshots.rs"]
mod tests;
