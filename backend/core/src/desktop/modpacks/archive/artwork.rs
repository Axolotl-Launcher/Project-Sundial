// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Snapshot optional project images alongside the new instance's staged files.

use std::{path::Path, time::Duration};

use axlauncher_scheduler_backend::SchedulerError;
use axlauncher_spi::{curseforge::Mod, modrinth::Project};
use axlauncher_storage::{InstanceArt, InstanceFiles};
use axlauncher_worker::Cancellation;

use crate::desktop::modpacks::blocking;
use crate::desktop::{
    content_catalog::{Provider, gallery_cover, images::project_image, lookup_summary},
    instance_queries::normalize_pack_artwork,
};

pub(in crate::desktop::modpacks) enum ArtworkSource {
    Modrinth(String),
    Urls {
        icon: Option<String>,
        cover: Option<String>,
    },
}

impl ArtworkSource {
    pub(in crate::desktop::modpacks) fn modrinth(project: &Project) -> Self {
        Self::Urls {
            icon: project.icon_url.clone(),
            cover: gallery_cover(&project.gallery),
        }
    }

    pub(in crate::desktop::modpacks) fn curseforge(project: &Mod) -> Self {
        Self::Urls {
            icon: project
                .logo
                .as_ref()
                .and_then(|image| image_url(&image.url, image.thumbnail_url.as_deref())),
            cover: project
                .screenshots
                .first()
                .and_then(|image| image_url(&image.url, image.thumbnail_url.as_deref())),
        }
    }

    async fn download(self) -> Images {
        let (icon, cover) = match self {
            Self::Urls { icon, cover } => (icon, cover),
            Self::Modrinth(id) => modrinth_urls(&id).await,
        };
        let (icon, cover) = tokio::join!(fetch(icon), fetch(cover));
        Images { icon, cover }
    }
}

fn image_url(original: &str, thumbnail: Option<&str>) -> Option<String> {
    Some(original)
        .filter(|value| !value.trim().is_empty())
        .or(thumbnail)
        .map(str::to_owned)
}

async fn modrinth_urls(id: &str) -> (Option<String>, Option<String>) {
    let lookup = lookup_summary(Provider::Modrinth, id);
    match tokio::time::timeout(Duration::from_secs(15), lookup).await {
        Ok(Ok(project)) if project.id == id => return (project.icon_url, project.cover_url),
        Ok(Ok(_)) => tracing::warn!("Mismatched Modrinth project for pack artwork"),
        Ok(Err(error)) => tracing::warn!(%error, "Could not load Modrinth pack artwork"),
        Err(_) => tracing::warn!("Modrinth pack artwork lookup timed out"),
    }
    (None, None)
}

async fn fetch(url: Option<String>) -> Option<Vec<u8>> {
    let url = url.filter(|url| !url.trim().is_empty())?;
    project_image(url)
        .await
        .inspect_err(|error| tracing::warn!(%error, "Could not download pack artwork"))
        .ok()
}

#[derive(Default)]
pub(in crate::desktop::modpacks) struct Images {
    icon: Option<Vec<u8>>,
    cover: Option<Vec<u8>>,
}

impl Images {
    pub(in crate::desktop::modpacks) async fn prepare(
        source: Option<ArtworkSource>,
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
    ) -> Result<(), SchedulerError> {
        if self.icon.is_none() && self.cover.is_none() {
            return Ok(());
        }
        let directory = directory.to_owned();
        blocking(move || {
            let files = InstanceFiles::new(&directory);
            save_image(&files, InstanceArt::Icon, self.icon);
            save_image(&files, InstanceArt::Cover, self.cover);
        })
        .await
    }
}

fn save_image(files: &InstanceFiles<'_>, kind: InstanceArt, data: Option<Vec<u8>>) {
    let Some(bytes) = data else { return };
    let saved =
        normalize_pack_artwork(kind, bytes).and_then(|png| files.set_pack_artwork(kind, &png));
    if let Err(error) = saved {
        tracing::warn!(?kind, %error, "Could not save pack artwork");
    }
}
