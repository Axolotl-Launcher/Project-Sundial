// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::{
    BrowseError, DataRoot, DesktopEvents, Instance, InstanceCommandError, InstanceRoot, Reply,
    browser, edit_error, submit,
};
use axlauncher_storage::{DiagnosticDirectory, InstanceArt, InstanceFiles, open_for_read};
use image::{ImageFormat, ImageReader, Limits, imageops::FilterType};
use std::{
    io::{self, Cursor, Read},
    path::{Path, PathBuf},
};

pub fn load_artwork(
    kind: InstanceArt,
    events: &DesktopEvents,
    entry: &Instance,
) -> Reply<Option<Vec<u8>>, BrowseError> {
    let directory = entry.location().directory().to_owned();
    browser::query(events, move || read(kind, &directory))
}

fn read(kind: InstanceArt, directory: &Path) -> io::Result<Option<Vec<u8>>> {
    let root = DiagnosticDirectory::open(directory)?;
    match root.file(&kind.relative_path()) {
        Ok(file) => normalize(kind, file).map(Some),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn save_artwork(
    kind: InstanceArt,
    events: &DesktopEvents,
    data: DataRoot,
    entry: Instance,
    source: Option<PathBuf>,
) -> Reply<Option<Vec<u8>>, InstanceCommandError> {
    let root = entry
        .location()
        .registered_root()
        .cloned()
        .map_or(InstanceRoot::Workspace, InstanceRoot::Minecraft);
    submit(events, root.scope(&data, events), move || {
        let bytes = source
            .map(|path| normalize(kind, open_for_read(&path)?))
            .transpose()
            .map_err(edit_error)?;
        let target = entry
            .content_instance()
            .ok_or_else(|| edit_error(io::ErrorKind::InvalidInput))?;
        let _writer = target.files(&data.0).map_err(edit_error)?;
        // Shared Minecraft instances still own their artwork in versions/<folder>.
        InstanceFiles::new(entry.location().directory())
            .set_artwork(kind, bytes.as_deref())
            .map_err(edit_error)?;
        Ok(bytes)
    })
}

fn normalize(kind: InstanceArt, file: impl Read) -> io::Result<Vec<u8>> {
    const MAX_BYTES: u64 = 16 * 1024 * 1024;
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

fn normalize_bytes(kind: InstanceArt, bytes: Vec<u8>, allow_gif: bool) -> io::Result<Vec<u8>> {
    let image = decode(&bytes, allow_gif)?;
    let (width, height) = match kind {
        InstanceArt::Icon => (256, 256),
        InstanceArt::Cover => (1920, 1080),
    };
    if image.width() > width || image.height() > height {
        return encode(image.resize(width, height, FilterType::Triangle));
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Ok(bytes);
    }
    encode(image)
}

fn decode(bytes: &[u8], allow_gif: bool) -> io::Result<image::DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    match reader.format() {
        Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP) => {}
        Some(ImageFormat::Gif) if allow_gif => {}
        _ => return Err(io::ErrorKind::InvalidData.into()),
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().map_err(io::Error::other)
}

fn encode(image: image::DynamicImage) -> io::Result<Vec<u8>> {
    let mut output = Cursor::new(Vec::new());
    image
        .to_rgba8()
        .write_to(&mut output, ImageFormat::Png)
        .map_err(io::Error::other)?;
    Ok(output.into_inner())
}
