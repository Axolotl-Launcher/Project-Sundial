// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::io::{Cursor, Read};

use axlauncher_domain::{is_portable_directory_name, maven};
use axlauncher_network_spi::{FetchError, FetchKind, Network};
use axlauncher_spi::{LoaderError, LoaderInstaller, LoaderKind};
use serde::Deserialize;

const BASE: &str = "https://bmclapi2.bangbang93.com/optifine";

const VERSION_PREFIX: &str = "OptiFine_";

const PATCHER_ENTRY: &str = "optifine/Patcher.class";

const PATCHER_CLASS: &str = "optifine.Patcher";

const TWEAKER_ENTRY: &str = "optifine/OptiFineTweaker.class";

const PREVIEW_MARKER: &str = "pre";

const GROUP: &str = "optifine";

const ARTIFACT: &str = "OptiFine";

const INSTALLER_SUFFIX: &str = "-installer.jar";

const LATEST: &str = "latest";
const STABLE: &str = "stable";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub stable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub version: String,
    pub installer: LoaderInstaller,
    pub library: String,
    pub module: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    Installer,
    Patcher,
}

#[derive(Deserialize)]
struct Entry {
    mcversion: String,
    #[serde(rename = "type")]
    kind: String,
    patch: String,
}

impl Entry {
    fn release(&self) -> Release {
        let patch = self.patch.to_ascii_lowercase();
        Release {
            version: format!("{}_{}", self.kind, self.patch),
            stable: !patch.contains(PREVIEW_MARKER),
        }
    }

    fn installer_url(&self, game_version: &str) -> String {
        format!("{BASE}/{game_version}/{}/{}", self.kind, self.patch)
    }
}

impl Plan {
    fn new(game_version: &str, entry: &Entry) -> Option<Self> {
        if !is_portable_directory_name(game_version)
            || !is_portable_directory_name(&entry.kind)
            || !is_portable_directory_name(&entry.patch)
        {
            return None;
        }
        let version = entry.release().version;
        let coordinate = coordinate(game_version, &version);
        let library = maven::path(&coordinate)?
            .to_string_lossy()
            .replace('\\', "/");
        let installer = LoaderInstaller {
            url: entry.installer_url(game_version),
            sha1: None,
            path: installer_path(game_version, &version)?,
        };
        Some(Self {
            installer,
            library,
            module: mod_file_name(game_version, &version),
            version,
        })
    }
}

// no-trace: lightweight value or path helper owned by the traced caller
pub fn coordinate(game_version: &str, version: &str) -> String {
    format!("{GROUP}:{ARTIFACT}:{game_version}_{version}")
}

// no-trace: lightweight value or path helper owned by the traced caller
pub fn mod_file_name(game_version: &str, version: &str) -> String {
    format!("OptiFine_{game_version}_{version}.jar")
}

// no-trace: lightweight value or path helper owned by the traced caller
pub fn normalize(game_version: &str, requested: &str) -> String {
    let mut value = requested.trim();
    if let Some(stripped) = value.strip_prefix(VERSION_PREFIX) {
        value = stripped;
    }
    if let Some(stripped) = value.strip_prefix(game_version)
        && let Some(stripped) = stripped.strip_prefix('_')
    {
        value = stripped;
    }
    value.to_owned()
}

fn installer_path(game_version: &str, version: &str) -> Option<String> {
    let stem = format!("{game_version}_{version}");
    let coordinate = format!("{GROUP}:{ARTIFACT}:{stem}");
    Some(
        maven::path(&coordinate)?
            .to_string_lossy()
            .replace('\\', "/")
            .replace(".jar", INSTALLER_SUFFIX),
    )
}

// no-trace: lightweight value or path helper owned by the traced caller
pub async fn releases<N: Network>(
    network: &N,
    game_version: &str,
) -> Result<Vec<Release>, LoaderError> {
    let url = format!("{BASE}/{game_version}");
    let entries = network
        .fetch_with(&url, FetchKind::UnverifiedMetadata, |response| {
            parse_entries(game_version, response)
        })
        .await?;
    Ok(entries.into_iter().map(|entry| entry.release()).collect())
}

fn parse_entries(
    game_version: &str,
    response: Result<Vec<u8>, FetchError>,
) -> Result<Vec<Entry>, LoaderError> {
    let loader = LoaderKind::OptiFine;
    let bytes = match response {
        Ok(bytes) => bytes,
        Err(FetchError::Rejected { body, .. }) if body.is_empty() => {
            return Err(no_versions(game_version));
        }
        Err(FetchError::Rejected { body, .. }) if is_empty_listing(&body) => {
            return Err(no_versions(game_version));
        }
        Err(source) => return Err(LoaderError::Unavailable { loader, source }),
    };
    let entries: Vec<Entry> =
        serde_json::from_slice(&bytes).map_err(|error| LoaderError::Malformed {
            loader,
            reason: format!("a listing that does not parse: {error}"),
        })?;
    let applicable: Vec<Entry> = entries
        .into_iter()
        .filter(|entry| {
            entry.mcversion == game_version
                && is_portable_directory_name(&entry.kind)
                && is_portable_directory_name(&entry.patch)
        })
        .collect();
    if applicable.is_empty() {
        return Err(no_versions(game_version));
    }
    Ok(applicable)
}

fn is_empty_listing(body: &[u8]) -> bool {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(body) else {
        return false;
    };
    value.as_array().is_some_and(|entries| entries.is_empty())
}

fn no_versions(game_version: &str) -> LoaderError {
    LoaderError::NoVersions {
        loader: LoaderKind::OptiFine,
        game_version: game_version.to_owned(),
    }
}

// no-trace: lightweight value or path helper owned by the traced caller
pub fn select(
    game_version: &str,
    releases: &[Release],
    requested: Option<&str>,
) -> Option<Release> {
    let requested = requested.map(str::trim).filter(|value| !value.is_empty());
    match requested.unwrap_or(LATEST) {
        LATEST => releases.last().cloned(),
        STABLE => releases
            .iter()
            .rev()
            .find(|release| release.stable)
            .or(releases.last())
            .cloned(),
        pinned => {
            let version = normalize(game_version, pinned);
            if !usable_version(&version) {
                return None;
            }
            releases
                .iter()
                .find(|release| release.version == version)
                .cloned()
        }
    }
}

// no-trace: lightweight value or path helper owned by the traced caller
pub fn plan(game_version: &str, release: &Release) -> Option<Plan> {
    let (kind, patch) = release.version.rsplit_once('_')?;
    Plan::new(
        game_version,
        &Entry {
            kind: kind.to_owned(),
            patch: patch.to_owned(),
            mcversion: game_version.to_owned(),
        },
    )
}

fn usable_version(version: &str) -> bool {
    version.rsplit_once('_').is_some_and(|(kind, patch)| {
        is_portable_directory_name(kind) && is_portable_directory_name(patch)
    })
}

// no-trace: lightweight value or path helper owned by the traced caller
pub fn output(installer: &[u8]) -> Output {
    match archive(installer) {
        Some(mut archive) => match archive.by_name(PATCHER_ENTRY) {
            Ok(_) => Output::Patcher,
            Err(_) => Output::Installer,
        },
        None => Output::Installer,
    }
}

// no-trace: lightweight value or path helper owned by the traced caller
pub fn patcher_class() -> &'static str {
    PATCHER_CLASS
}

// no-trace: lightweight value or path helper owned by the traced caller
pub fn complete(jar: &[u8]) -> bool {
    let Some(mut archive) = archive(jar) else {
        return false;
    };
    let Ok(mut entry) = archive.by_name(TWEAKER_ENTRY) else {
        return false;
    };
    let mut bytes = Vec::new();
    entry
        .read_to_end(&mut bytes)
        .is_ok_and(|_| !bytes.is_empty())
}

fn archive(bytes: &[u8]) -> Option<zip::ZipArchive<Cursor<&[u8]>>> {
    zip::ZipArchive::new(Cursor::new(bytes)).ok()
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/installation/loader/src/optifine.rs"]
mod tests;
