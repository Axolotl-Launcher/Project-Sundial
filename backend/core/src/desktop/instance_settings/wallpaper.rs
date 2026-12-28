// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Choose one landscape image in memory before entering the instance write lane.

use super::{
    ArtworkImage, DataRoot, DesktopEvents, Instance, InstanceArt, InstanceCommandError, Reply,
    artwork::{MAX_BYTES, commit_artwork, normalize_bytes},
};
use crate::desktop::{
    DesktopRuntime,
    content_catalog::{Wallpaper, WallpaperError},
};
use image::ImageReader;
use std::io::{self, Cursor, Read};
use zip::ZipArchive;

type Archive<'a> = ZipArchive<Cursor<&'a [u8]>>;

pub struct WallpaperCover(Vec<u8>);

pub async fn download_wallpaper(
    runtime: &DesktopRuntime,
    item: Wallpaper,
    cancelled: impl Future<Output = ()> + Send + 'static,
) -> Result<WallpaperCover, WallpaperError> {
    let name = item.archive_name().to_owned();
    let zip = runtime
        .background(async move {
            tokio::select! {
                biased;
                () = cancelled => Err(WallpaperError::Unavailable),
                bytes = item.download() => bytes,
            }
        })
        .await
        .map_err(|_| WallpaperError::Unavailable)??;
    cover(&zip, &name).map_err(|_| WallpaperError::InvalidResponse)
}

pub fn save_wallpaper(
    events: &DesktopEvents,
    data: DataRoot,
    entry: Instance,
    cover: WallpaperCover,
) -> Reply<Option<ArtworkImage>, InstanceCommandError> {
    commit_artwork(InstanceArt::Cover, events, data, entry, move || {
        Ok(Some(cover.0))
    })
}

fn cover(bytes: &[u8], name: &str) -> io::Result<WallpaperCover> {
    let mut zip = archive(bytes)?;
    // Some collections bundle the main wallpaper with separate, unrelated bonus ZIPs.
    let image = if let Some(index) = zip.index_for_name(name) {
        let inner = read_member(&mut zip, index, 32 * 1024 * 1024)?;
        landscape(&mut archive(&inner)?)?
    } else {
        landscape(&mut zip)?
    };
    Ok(WallpaperCover(image))
}

fn archive(bytes: &[u8]) -> io::Result<Archive<'_>> {
    let zip = ZipArchive::new(Cursor::new(bytes))?;
    if zip.len() > 256 || zip.has_duplicate_names() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(zip)
}

fn read_member(zip: &mut Archive<'_>, index: usize, limit: u64) -> io::Result<Vec<u8>> {
    let file = zip.by_index(index)?;
    let size = file.size();
    if !file.is_file() || file.is_symlink() || size > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::new();
    file.take(size + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != size {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

fn landscape(zip: &mut Archive<'_>) -> io::Result<Vec<u8>> {
    let mut budget = 64 * 1024 * 1024_u64;
    let mut candidates = Vec::new();
    for index in 0..zip.len() {
        let file = zip.by_index_data(index)?;
        let Some(path) = file.enclosed_name() else {
            continue;
        };
        if file.size() > MAX_BYTES
            || !file.is_file()
            || file.is_symlink()
            || path.starts_with("__MACOSX")
            || path
                .file_name()
                .is_some_and(|name| name.as_encoded_bytes().starts_with(b"."))
            || !path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| {
                    matches!(
                        ext.to_ascii_lowercase().as_str(),
                        "jpg" | "jpeg" | "png" | "webp"
                    )
                })
        {
            continue;
        }
        budget = budget
            .checked_sub(file.size())
            .ok_or(io::ErrorKind::FileTooLarge)?;
        let bytes = read_member(zip, index, MAX_BYTES)?;
        let Some(score) = quality(&bytes) else {
            continue;
        };
        candidates.push((score, bytes));
    }
    candidates.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    for (_, bytes) in candidates {
        match normalize_bytes(InstanceArt::Cover, bytes, false) {
            Err(error) if error.kind() == io::ErrorKind::InvalidData => continue,
            result => return result,
        }
    }
    Err(io::ErrorKind::InvalidData.into())
}

// Use real dimensions. Some ZIPs contain JPEGs with PNG names and multiple 1080p variants.
fn quality(bytes: &[u8]) -> Option<(bool, u32, u32, usize)> {
    let (width, height) = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()?;
    if width <= height || height == 0 || width > 8192 {
        return None;
    }
    Some((
        (width, height) == (1920, 1080),
        width.min(1920),
        height.min(1080),
        bytes.len(),
    ))
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/instance_settings/wallpaper.rs"]
mod tests;
