// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::io;
use std::path::{Path, PathBuf};

use axlauncher_install::prepare::{Prepared, Progress};
use axlauncher_launch::{Version, resolve};
use axlauncher_spi::{LoaderProfile, LoaderResolution};
use axlauncher_storage::{GameDir, VersionPath, processor_marker::ProcessorMarker, write_atomic};
use axlauncher_worker::Cancellation;

mod error;
mod installer;

pub use error::{LoaderInstallError, PlaceError};

const MAX_ID_LEN: usize = 120;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub version_id: String,
    pub document: PathBuf,
    pub files: usize,
}

// no-trace: writes a resolved loader profile; installation owns the operation span.
pub fn place(game_root: &GameDir, profile: &LoaderProfile) -> Result<Placed, PlaceError> {
    place_version(game_root, profile).map(|(placed, _)| placed)
}

fn place_version(
    game_root: &GameDir,
    profile: &LoaderProfile,
) -> Result<(Placed, Version), PlaceError> {
    check_id(&profile.version_id)?;
    let document = game_root.version_path(&profile.version_id, VersionPath::Document);
    let files = embedded_paths(profile)?;
    let version = resolve_profile(game_root, profile)?;
    let unchanged = profile.launch.id == version.id
        && profile.launch.inherits_from.is_none()
        && profile.launch.jar.is_some();
    let encoded;
    let bytes = if unchanged {
        profile.document.persistence_bytes()
    } else {
        encoded = serde_json::to_vec(&version).map_err(|source| PlaceError::Document {
            id: profile.version_id.clone(),
            source,
        })?;
        &encoded
    };
    write_embedded(game_root, files)?;
    write(&document, bytes)?;

    Ok((
        Placed {
            version_id: profile.version_id.clone(),
            document,
            files: profile.files.len(),
        },
        version,
    ))
}

pub(crate) fn embedded_paths(profile: &LoaderProfile) -> Result<Vec<(PathBuf, &[u8])>, PlaceError> {
    profile
        .files
        .iter()
        .map(|file| {
            safe_relative(&file.path)
                .map(|path| (path, file.bytes.as_slice()))
                .ok_or_else(|| PlaceError::InvalidPath {
                    path: file.path.clone(),
                })
        })
        .collect()
}

pub(crate) fn write_embedded(
    game_root: &GameDir,
    files: Vec<(PathBuf, &[u8])>,
) -> Result<(), PlaceError> {
    for (relative, bytes) in files {
        write(&game_root.root().join(relative), bytes)?;
    }
    Ok(())
}

fn resolve_profile(game_root: &GameDir, profile: &LoaderProfile) -> Result<Version, PlaceError> {
    let mut version = profile.launch.clone();
    if let Some(jar) = &version.jar
        && axlauncher_install::vanilla::check_id(jar).is_err()
    {
        return Err(PlaceError::InvalidId { id: jar.clone() });
    }
    if version
        .inherits_from
        .as_deref()
        .is_some_and(|parent| parent == profile.version_id)
    {
        return Err(PlaceError::InvalidId {
            id: profile.version_id.clone(),
        });
    }
    version.id.clone_from(&profile.version_id);
    resolve(game_root, version).map_err(|source| PlaceError::Inheritance { source })
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), PlaceError> {
    write_atomic(path, bytes).map_err(|source| PlaceError::Write {
        path: path.to_path_buf(),
        source,
    })
}

fn check_id(id: &str) -> Result<(), PlaceError> {
    let usable = !matches!(id, "" | "." | "..")
        && id.len() <= MAX_ID_LEN
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+'));
    if usable && axlauncher_install::vanilla::check_id(id).is_ok() {
        Ok(())
    } else {
        Err(PlaceError::InvalidId { id: id.to_owned() })
    }
}

fn safe_relative(path: &str) -> Option<PathBuf> {
    if path.is_empty() || path.starts_with('/') || path.contains(['\\', ':']) {
        return None;
    }
    let mut relative = PathBuf::new();
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return None;
        }
        relative.push(segment);
    }
    Some(relative)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoaderInstalled {
    pub version_id: String,
    pub prepared: Prepared,
}

pub struct InstallRequest<
    'a,
    N: axlauncher_network_spi::Network,
    D: axlauncher_download_spi::FileDownloader,
    L: axlauncher_spi::ModLoader,
    J: axlauncher_spi::Java,
> {
    pub network: &'a N,
    pub downloader: &'a D,
    pub loader: &'a L,
    pub java: &'a J,
    pub game_root: &'a GameDir,
    pub request: axlauncher_spi::LoaderRequest,
    pub target: &'a axlauncher_launch::Target,
    pub concurrency: usize,
}

impl<N, D, L, J> InstallRequest<'_, N, D, L, J>
where
    N: axlauncher_network_spi::Network,
    D: axlauncher_download_spi::FileDownloader,
    L: axlauncher_spi::ModLoader,
    J: axlauncher_spi::Java,
{
    pub async fn install(
        &self,
        report: impl FnMut(Progress),
    ) -> Result<LoaderInstalled, LoaderInstallError> {
        self.install_cancellable(&Cancellation::default(), report)
            .await
    }

    pub(crate) async fn install_cancellable(
        &self,
        cancel: &Cancellation,
        mut report: impl FnMut(Progress),
    ) -> Result<LoaderInstalled, LoaderInstallError> {
        let (version, prepared) = tokio::select! {
            biased;
            () = cancel.cancelled() => return Err(LoaderInstallError::Cancelled),
            result = self.prepare(&mut report) => result?,
        };
        self.finish_install(&version, &prepared, cancel, &mut report)
            .await?;
        Ok(LoaderInstalled {
            version_id: version.id,
            prepared,
        })
    }

    async fn prepare(
        &self,
        mut report: impl FnMut(Progress),
    ) -> Result<(Version, Prepared), LoaderInstallError> {
        let game = &self.request.game_version;
        axlauncher_install::vanilla::check_id(game).map_err(LoaderInstallError::Vanilla)?;
        report(Progress::Version);
        let (vanilla, resolution) = tokio::join!(
            crate::vanilla::ensure_version(self.network, self.game_root, game),
            self.loader.resolve(self.request.clone()),
        );
        vanilla.map_err(LoaderInstallError::Vanilla)?;
        report(Progress::Loader);
        let profile = self
            .profile(resolution.map_err(LoaderInstallError::Provider)?)
            .await?;
        let (_, version) =
            place_version(self.game_root, &profile).map_err(LoaderInstallError::Place)?;

        let prepared = crate::prepare::prepare_reporting(
            self.network,
            self.downloader,
            crate::prepare::Placement::shared(self.game_root),
            &version,
            self.target,
            self.concurrency,
            report,
        )
        .await
        .map_err(LoaderInstallError::Prepare)?;

        Ok((version, prepared))
    }

    // no-trace: resolves a loader profile from a profile or installer; installation owns the operation span.
    pub(crate) async fn profile(
        &self,
        resolution: LoaderResolution,
    ) -> Result<LoaderProfile, LoaderInstallError> {
        let (primary, alternate) = match resolution {
            LoaderResolution::Profile(profile) => return Ok(*profile),
            LoaderResolution::Installer { primary, alternate } => (primary, alternate),
        };
        let bytes = installer::download(
            self.downloader,
            self.game_root,
            &primary,
            alternate.as_ref(),
        )
        .await?;
        self.loader
            .installer_profile(&bytes, &self.request.game_version)
            .map_err(LoaderInstallError::Provider)
    }

    async fn finish_install(
        &self,
        version: &Version,
        prepared: &Prepared,
        cancel: &Cancellation,
        report: &mut impl FnMut(Progress),
    ) -> Result<(), LoaderInstallError> {
        if let Some(failure) = prepared.failures.first() {
            return Err(LoaderInstallError::Incomplete {
                failure: failure.clone(),
            });
        }
        let marker = |error: io::Error| LoaderInstallError::Incomplete {
            failure: format!(
                "Cannot update processor readiness for {}: {error}",
                version.id
            ),
        };
        if version.processors.is_empty() {
            return axlauncher_install::loader::check_files(
                self.game_root,
                &version.id,
                self.target,
            )
            .map_err(|failure| LoaderInstallError::Incomplete { failure });
        }
        let java = processor_java(self.java, version)?;
        report(Progress::Processors);
        let flag = ProcessorMarker::for_version(self.game_root, &version.id);
        let retry = flag.is_incomplete().map_err(marker)?;
        flag.begin().map_err(marker)?;
        crate::processors::run(
            &java,
            self.game_root,
            crate::processors::ProcessorSource {
                minecraft: &self.request.game_version,
                client: None,
            },
            version,
            self.target,
            retry,
            cancel,
        )
        .await
        .map_err(LoaderInstallError::Processors)?;
        axlauncher_install::prepare::check_local_files(
            self.game_root,
            self.game_root.root(),
            version,
            self.target,
        )
        .map_err(|failure| LoaderInstallError::Incomplete { failure })?;
        flag.complete().map_err(marker)
    }
}

// no-trace: delegates to the loader host that reports loader progress and errors
pub(crate) async fn installer_bytes(
    downloader: &impl axlauncher_download_spi::FileDownloader,
    game_root: &GameDir,
    installer: &axlauncher_spi::LoaderInstaller,
) -> Result<Vec<u8>, LoaderInstallError> {
    installer::download(downloader, game_root, installer, None).await
}

pub(crate) fn processor_java(
    java: &impl axlauncher_spi::Java,
    version: &Version,
) -> Result<PathBuf, LoaderInstallError> {
    let required = version
        .java_version
        .as_ref()
        .map_or_else(legacy_default_processor_java, |java| java.major);
    java.executable_for(required, axlauncher_spi::JavaMode::Console)
        .ok_or(LoaderInstallError::Java { required })
}

#[axlauncher_attributes::compat(
    reason = "Default missing manifest javaVersion to Java 8 for pre-1.17 loader manifests",
    remove_when = "Pre-1.17 loader manifests omitting javaVersion are dropped"
)]
const fn legacy_default_processor_java() -> u32 {
    8
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/installation/install_runtime/src/loader/lifecycle.rs"]
mod lifecycle_tests;
#[cfg(test)]
#[path = "../../../../../tests/backend/owners/installation/install_runtime/src/loader.rs"]
mod tests;
