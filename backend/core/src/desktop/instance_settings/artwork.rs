// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    BrowseError, DataRoot, DesktopEvents, Instance, InstanceCommandError, InstanceRoot, Reply,
    browser, edit_error, submit,
};
use axlauncher_image_format::ImageFormat as SniffedImageFormat;
use axlauncher_storage::{DiagnosticDirectory, InstanceArt, InstanceFiles, open_for_read};
use image::{ImageFormat, ImageReader, Limits, imageops::FilterType};
use std::{
    io::{self, Cursor, Read},
    path::{Path, PathBuf},
};

#[derive(Debug, PartialEq, Eq)]
pub enum ArtworkImage {
    Custom(Vec<u8>),
    Pack(Vec<u8>),
}

pub fn load_artwork(
    kind: InstanceArt,
    events: &DesktopEvents,
    entry: &Instance,
) -> Reply<Option<ArtworkImage>, BrowseError> {
    let directory = entry.location().directory().to_owned();
    browser::query(events, move || read(kind, &directory))
}

fn read(kind: InstanceArt, directory: &Path) -> io::Result<Option<ArtworkImage>> {
    let root = DiagnosticDirectory::open(directory)?;
    match root.file(&kind.relative_path()) {
        Ok(file) => normalize(kind, file).map(ArtworkImage::Custom).map(Some),
        Err(error) if error.kind() == io::ErrorKind::NotFound => read_pack(kind, &root),
        Err(error) => Err(error),
    }
}

fn read_pack(kind: InstanceArt, root: &DiagnosticDirectory) -> io::Result<Option<ArtworkImage>> {
    match root.file(&kind.pack_relative_path()) {
        Ok(file) => match normalize(kind, file) {
            Ok(bytes) => Ok(Some(ArtworkImage::Pack(bytes))),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::InvalidData | io::ErrorKind::FileTooLarge
                ) =>
            {
                tracing::warn!(?kind, %error, "Ignoring invalid installed pack artwork");
                Ok(None)
            }
            Err(error) => Err(error),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

// no-trace: delegates to the traced browser query
pub fn preview_artwork(
    kind: InstanceArt,
    source: PathBuf,
    events: &DesktopEvents,
) -> Reply<Vec<u8>, BrowseError> {
    browser::query(events, move || normalize(kind, open_for_read(&source)?))
}

pub(in crate::desktop) fn write_creation(
    kind: InstanceArt,
    source: &Path,
    directory: &Path,
) -> io::Result<()> {
    let bytes = normalize(kind, open_for_read(source)?)?;
    InstanceFiles::new(directory).set_artwork(kind, Some(&bytes))
}

pub fn save_artwork(
    kind: InstanceArt,
    events: &DesktopEvents,
    data: DataRoot,
    entry: Instance,
    source: Option<PathBuf>,
) -> Reply<Option<ArtworkImage>, InstanceCommandError> {
    commit_artwork(kind, events, data, entry, move || {
        source
            .map(|path| normalize(kind, open_for_read(&path)?))
            .transpose()
    })
}

pub(super) fn commit_artwork(
    kind: InstanceArt,
    events: &DesktopEvents,
    data: DataRoot,
    entry: Instance,
    prepare: impl FnOnce() -> io::Result<Option<Vec<u8>>> + Send + 'static,
) -> Reply<Option<ArtworkImage>, InstanceCommandError> {
    let root = entry
        .location()
        .registered_root()
        .cloned()
        .map_or(InstanceRoot::Workspace, InstanceRoot::Minecraft);
    submit(events, root.scope(&data, events), move || {
        let bytes = prepare().map_err(edit_error)?;
        let target = entry
            .content_instance()
            .ok_or_else(|| edit_error(io::ErrorKind::InvalidInput))?;
        let _writer = target.files(&data.0).map_err(edit_error)?;
        let directory = entry.location().directory();
        let files = InstanceFiles::new(directory);
        if let Some(bytes) = bytes {
            files.set_artwork(kind, Some(&bytes)).map_err(edit_error)?;
            return Ok(Some(ArtworkImage::Custom(bytes)));
        }
        let root = DiagnosticDirectory::open(directory).map_err(edit_error)?;
        let original = read_pack(kind, &root).map_err(edit_error)?;
        files.set_artwork(kind, None).map_err(edit_error)?;
        Ok(original)
    })
}

pub(super) const MAX_BYTES: u64 = 16 * 1024 * 1024;

fn normalize(kind: InstanceArt, file: impl Read) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    normalize_bytes(kind, bytes, false)
}

pub(in crate::desktop) fn normalize_pack_artwork(
    kind: InstanceArt,
    bytes: Vec<u8>,
) -> io::Result<Vec<u8>> {
    normalize_bytes(kind, bytes, true)
}

pub(super) fn normalize_bytes(
    kind: InstanceArt,
    bytes: Vec<u8>,
    allow_gif: bool,
) -> io::Result<Vec<u8>> {
    let image = decode(&bytes, allow_gif)?;
    let (width, height) = match kind {
        InstanceArt::Icon => (256, 256),
        InstanceArt::Cover => (1920, 1080),
    };
    if image.width() > width || image.height() > height {
        return encode(image.resize(width, height, FilterType::Triangle));
    }
    if SniffedImageFormat::sniff(&bytes) == Some(SniffedImageFormat::Png) {
        return Ok(bytes);
    }
    encode(image)
}

fn decode(bytes: &[u8], allow_gif: bool) -> io::Result<image::DynamicImage> {
    reader(bytes, allow_gif)?
        .decode()
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

pub(super) fn reader(bytes: &[u8], allow_gif: bool) -> io::Result<ImageReader<Cursor<&[u8]>>> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    match reader.format() {
        Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP) => {}
        Some(ImageFormat::Gif) if allow_gif => {}
        _ => return Err(io::ErrorKind::InvalidData.into()),
    }
    reader.limits(limits());
    Ok(reader)
}

pub(super) const MAX_DECODED_BYTES: u64 = 128 * 1024 * 1024;

pub(super) fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(MAX_DECODED_BYTES);
    limits
}

pub(super) fn encode(image: image::DynamicImage) -> io::Result<Vec<u8>> {
    let mut output = Cursor::new(Vec::new());
    image
        .to_rgba8()
        .write_to(&mut output, ImageFormat::Png)
        .map_err(io::Error::other)?;
    Ok(output.into_inner())
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/instance_settings/artwork.rs"]
mod tests;
