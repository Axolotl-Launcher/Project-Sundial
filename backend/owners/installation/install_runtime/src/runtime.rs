// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::{Component, Path, PathBuf};

use axlauncher_download_spi::FileDownloader;
use axlauncher_network::verify;
use axlauncher_network_spi::{FetchError, FetchKind, Network};
#[cfg(test)]
use axlauncher_storage::DirectoryDocument;

use serde::Deserialize;

use axlauncher_install::prepare::Progress;

mod lock;
mod objects;
mod record;

pub use lock::{LocalRuntimeLock, RuntimeLock};
use objects::{Downloads, place_files};

const RUNTIME_INDEX: &str = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";

const JAVA_BIN: &str = if cfg!(windows) { "java.exe" } else { "java" };

#[axlauncher_attributes::compat_scope]
pub fn component_for(major: u32) -> Option<&'static str> {
    match major {
        #[compat(
            reason = "Map Java 8 to Mojang legacy jre-legacy runtime component for pre-1.17 Minecraft",
            remove_when = "Minecraft versions requiring Java 8 are dropped"
        )]
        8 => Some("jre-legacy"),
        16 => Some("java-runtime-alpha"),
        17 => Some("java-runtime-gamma"),
        21 => Some("java-runtime-delta"),
        25 => Some("java-runtime-epsilon"),
        _ => None,
    }
}

pub fn platform() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Some("windows-x64"),
        ("windows", "x86") => Some("windows-x86"),
        ("windows", "aarch64") => Some("windows-arm64"),
        ("macos", "x86_64") => Some("mac-os"),
        ("macos", "aarch64") => Some("mac-os-arm64"),
        ("linux", "x86_64") => Some("linux"),
        ("linux", "x86") => Some("linux-i386"),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledRuntime {
    pub java: PathBuf,
    pub full_version: String,
    pub major: u32,
    pub component: String,
}

#[derive(Debug)]
pub enum RuntimeError {
    Unsupported { major: u32 },
    UnsupportedPlatform,
    Transfer { path: PathBuf, reason: String },
    Fetch { url: String, source: FetchError },
    Verify { path: String },
    Malformed { reason: String },
    Write { path: PathBuf, source: io::Error },
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported { major } => {
                write!(
                    formatter,
                    "no published Java runtime provides version {major}"
                )
            }
            Self::Transfer { path, reason } => {
                write!(formatter, "cannot download {}: {reason}", path.display())
            }
            Self::UnsupportedPlatform => {
                formatter.write_str("this platform has no published Java runtime")
            }
            Self::Fetch { url, source } => write!(formatter, "cannot fetch {url}: {source}"),
            Self::Verify { path } => write!(formatter, "{path} failed its SHA-1 check"),
            Self::Malformed { reason } => write!(formatter, "invalid runtime metadata: {reason}"),
            Self::Write { path, source } => {
                write!(formatter, "cannot write {}: {source}", path.display())
            }
        }
    }
}

impl std::error::Error for RuntimeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Fetch { source, .. } => Some(source),
            Self::Write { source, .. } => Some(source),
            Self::Unsupported { .. }
            | Self::UnsupportedPlatform
            | Self::Verify { .. }
            | Self::Malformed { .. }
            | Self::Transfer { .. } => None,
        }
    }
}

type Index = BTreeMap<String, BTreeMap<String, Vec<Entry>>>;

#[derive(Deserialize)]
struct Entry {
    version: EntryVersion,
    manifest: ManifestRef,
}

#[derive(Deserialize)]
struct EntryVersion {
    name: String,
}

#[derive(Deserialize)]
struct ManifestRef {
    url: String,
    sha1: String,
}

#[derive(Deserialize)]
struct RuntimeManifest {
    files: BTreeMap<String, RuntimeFile>,
}

#[derive(Deserialize)]
pub(super) struct RuntimeFile {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    executable: bool,
    #[serde(default)]
    downloads: Option<Downloads>,
}

impl RuntimeFile {
    pub(super) fn digest(&self) -> Option<&str> {
        self.downloads
            .as_ref()?
            .raw
            .as_ref()
            .map(|raw| raw.sha1.as_str())
    }
}

pub async fn install(
    network: &impl Network,
    files: &impl FileDownloader,
    lock: &impl RuntimeLock,
    runtimes: &Path,
    major: u32,
    concurrency: usize,
    mut report: impl FnMut(Progress),
) -> Result<InstalledRuntime, RuntimeError> {
    let component = component_for(major).ok_or(RuntimeError::Unsupported { major })?;
    let platform = platform().ok_or(RuntimeError::UnsupportedPlatform)?;
    let directory = runtimes.join(component);
    let guard = lock.hold(&directory).await?;
    let result = install_locked(
        network,
        files,
        &directory,
        (platform, component, major),
        concurrency,
        &mut report,
    )
    .await;
    let release = lock.release(guard);
    result.and_then(|runtime| release.map(|()| runtime))
}

async fn install_locked(
    network: &impl Network,
    files: &impl FileDownloader,
    directory: &Path,
    (platform, component, major): (&str, &str, u32),
    concurrency: usize,
    report: &mut impl FnMut(Progress),
) -> Result<InstalledRuntime, RuntimeError> {
    report(Progress::Version);

    let entry = runtime_entry(network, platform, component, major).await?;

    let java = executable_in(directory, platform);
    if let Some(recorded) = record::read(directory)
        && java.is_file()
        && record::matches(directory, &recorded)
    {
        return Ok(installed(java, &entry.version.name, major, component));
    }

    record::invalidate(directory)?;
    let manifest = runtime_manifest(network, &entry.manifest).await?;
    let recorded = record::from_manifest(&manifest.files);
    place_files(files, directory, manifest.files, concurrency, report).await?;
    if !java.is_file() {
        return Err(RuntimeError::Malformed {
            reason: format!("the runtime has no {}", java.display()),
        });
    }
    record::publish(directory, &recorded)?;
    report(Progress::Finishing);
    Ok(installed(java, &entry.version.name, major, component))
}

async fn runtime_manifest(
    network: &impl Network,
    reference: &ManifestRef,
) -> Result<RuntimeManifest, RuntimeError> {
    let bytes = verified(
        network,
        &reference.url,
        &reference.sha1,
        FetchKind::Metadata,
    )
    .await?;
    serde_json::from_slice(&bytes).map_err(|error| RuntimeError::Malformed {
        reason: error.to_string(),
    })
}

fn installed(java: PathBuf, full_version: &str, major: u32, component: &str) -> InstalledRuntime {
    InstalledRuntime {
        java,
        full_version: full_version.to_owned(),
        major,
        component: component.to_owned(),
    }
}

fn executable_in(directory: &Path, platform: &str) -> PathBuf {
    home_of(directory, platform).join("bin").join(JAVA_BIN)
}

pub fn home_of(directory: &Path, platform: &str) -> PathBuf {
    if platform.starts_with("mac-os") {
        return directory.join("jre.bundle/Contents/Home");
    }
    directory.to_path_buf()
}

async fn verified(
    network: &impl Network,
    url: &str,
    sha1: &str,
    kind: FetchKind,
) -> Result<Vec<u8>, RuntimeError> {
    network
        .fetch_with(url, kind, |response| {
            let bytes = response.map_err(|source| fetch_error(url, source))?;
            if !verify(&bytes, sha1) {
                return Err(RuntimeError::Verify { path: url.into() });
            }
            Ok(bytes)
        })
        .await
}

pub(super) fn safe_join(root: &Path, name: &str) -> Option<PathBuf> {
    let mut relative = PathBuf::new();
    for component in Path::new(name).components() {
        match component {
            Component::Normal(part) => relative.push(part),
            _ => return None,
        }
    }
    let path = root.join(relative);
    (path != root && !path.starts_with(axlauncher_storage::ManagedFile::RuntimeStaging.path(root)))
        .then_some(path)
}

async fn runtime_entry(
    network: &impl Network,
    platform: &str,
    component: &str,
    major: u32,
) -> Result<Entry, RuntimeError> {
    network
        .fetch_with(RUNTIME_INDEX, FetchKind::UnverifiedMetadata, |response| {
            let bytes = response.map_err(|source| fetch_error(RUNTIME_INDEX, source))?;
            let mut index: Index =
                serde_json::from_slice(&bytes).map_err(|error| RuntimeError::Malformed {
                    reason: error.to_string(),
                })?;
            index
                .get_mut(platform)
                .and_then(|components| components.remove(component))
                .and_then(|entries| entries.into_iter().next())
                .ok_or(RuntimeError::Unsupported { major })
        })
        .await
}

fn fetch_error(url: &str, source: FetchError) -> RuntimeError {
    RuntimeError::Fetch {
        url: url.into(),
        source,
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/installation/install_runtime/src/runtime.rs"]
mod tests;
