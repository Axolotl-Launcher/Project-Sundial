// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::{path::Path, time::Duration};

use axlauncher_scheduler_backend::SchedulerError;
use axlauncher_spi::{curseforge::Mod, modrinth::Project};
use axlauncher_storage::{InstanceArt, InstanceFiles};
use axlauncher_worker::Cancellation;

use crate::desktop::modpacks::blocking;
use crate::desktop::{
    content_catalog::{Provider, gallery_cover, images::pack_image, lookup_summary},
    instance_queries::normalize_pack_artwork,
};

const LOOKUP_TIMEOUT: std::time::Duration = Duration::from_secs(15);

pub(in crate::desktop::modpacks) enum ImageSource {
    Url(String),
    #[cfg(test)]
    Fixture(Box<dyn Fn() -> Option<Vec<u8>> + Send + Sync>),
}

pub(in crate::desktop::modpacks) enum ArtworkSource {
    Modrinth(String),
    Urls {
        icon: Option<ImageSource>,
        cover: Option<ImageSource>,
    },
}

impl ArtworkSource {
    pub(in crate::desktop::modpacks) fn task_artwork(
        &self,
    ) -> Option<crate::desktop::downloads::TaskArtwork> {
        let Self::Urls { icon, cover } = self else {
            return None;
        };
        let url = |source: &Option<ImageSource>| match source {
            Some(ImageSource::Url(url)) => Some(url.clone()),
            _ => None,
        };
        Some(crate::desktop::downloads::TaskArtwork {
            icons: url(icon).into_iter().collect(),
            cover: url(cover),
            ..Default::default()
        })
    }

    fn urls(icon: Option<String>, cover: Option<String>) -> Self {
        Self::Urls {
            icon: icon.map(ImageSource::Url),
            cover: cover.map(ImageSource::Url),
        }
    }

    pub(in crate::desktop::modpacks) fn modrinth(project: &Project) -> Self {
        Self::urls(project.icon_url.clone(), gallery_cover(&project.gallery))
    }

    pub(in crate::desktop::modpacks) fn curseforge(project: &Mod) -> Self {
        Self::urls(
            project
                .logo
                .as_ref()
                .and_then(|image| image_url(&image.url, image.thumbnail_url.as_deref())),
            project
                .screenshots
                .first()
                .and_then(|image| image_url(&image.url, image.thumbnail_url.as_deref())),
        )
    }

    async fn download(&mut self) -> Images {
        if let Self::Modrinth(id) = self
            && let Some(urls) = modrinth_urls(id).await
        {
            *self = urls;
        }
        let Self::Urls { icon, cover } = self else {
            return Images::default();
        };
        let (icon, cover) = tokio::join!(fetch(icon.as_ref()), fetch(cover.as_ref()));
        Images { icon, cover }
    }
}

fn image_url(original: &str, thumbnail: Option<&str>) -> Option<String> {
    Some(original)
        .filter(|value| !value.trim().is_empty())
        .or(thumbnail)
        .map(str::to_owned)
}

async fn modrinth_urls(id: &str) -> Option<ArtworkSource> {
    let lookup = lookup_summary(Provider::Modrinth, id);
    match tokio::time::timeout(LOOKUP_TIMEOUT, lookup).await {
        Ok(Ok(project)) if project.id == id => {
            return Some(ArtworkSource::urls(project.icon_url, project.cover_url));
        }
        Ok(Ok(_)) => tracing::warn!("Mismatched Modrinth project for pack artwork"),
        Ok(Err(error)) => tracing::warn!(%error, "Could not load Modrinth pack artwork"),
        Err(_) => tracing::warn!("Modrinth pack artwork lookup timed out"),
    }
    None
}

async fn fetch(source: Option<&ImageSource>) -> Option<Vec<u8>> {
    match source? {
        ImageSource::Url(url) => pack_image(url.clone())
            .await
            .inspect_err(|error| tracing::warn!(%error, "Could not download pack artwork"))
            .ok(),
        #[cfg(test)]
        ImageSource::Fixture(fetch) => fetch(),
    }
}

#[derive(Default)]
pub(in crate::desktop::modpacks) struct Images {
    icon: Option<Vec<u8>>,
    cover: Option<Vec<u8>>,
}

impl Images {
    pub(in crate::desktop::modpacks) async fn prepare(
        source: Option<&mut ArtworkSource>,
        cancel: &Cancellation,
    ) -> Self {
        let Some(source) = source else {
            return Self::default();
        };
        tokio::select! {
            biased;
            () = cancel.cancelled() => Self::default(),
            images = source.download() => images,
        }
    }

    pub(in crate::desktop::modpacks) async fn save(
        self,
        directory: &Path,
        source: Option<&mut ArtworkSource>,
    ) -> Result<(), SchedulerError> {
        if self.icon.is_none() && self.cover.is_none() {
            return Ok(());
        }
        let directory = directory.to_owned();
        let (saved_icon, saved_cover) = blocking(move || {
            let files = InstanceFiles::new(&directory);
            (
                save_image(&files, InstanceArt::Icon, self.icon),
                save_image(&files, InstanceArt::Cover, self.cover),
            )
        })
        .await?;
        let Some(ArtworkSource::Urls { icon, cover }) = source else {
            return Ok(());
        };
        if saved_icon {
            *icon = None;
        }
        if saved_cover {
            *cover = None;
        }
        Ok(())
    }
}

fn save_image(files: &InstanceFiles<'_>, kind: InstanceArt, data: Option<Vec<u8>>) -> bool {
    let Some(bytes) = data else { return false };
    let saved =
        normalize_pack_artwork(kind, bytes).and_then(|png| files.set_pack_artwork(kind, &png));
    saved
        .inspect_err(|error| tracing::warn!(?kind, %error, "Could not save pack artwork"))
        .is_ok()
}
