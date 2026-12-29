// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! The port for resolving mod loader versions and installation profiles.
//!
//! Fabric, Legacy Fabric and Quilt publish profiles directly. Forge and
//! NeoForge resolve to an installer archive. Installation downloads and verifies
//! that file, then passes its bytes back to the provider to read the profile.
//! Providers need no filesystem, Java or launcher state.

use std::fmt;
use std::future::Future;

use axlauncher_network_spi::FetchError;

/// Which mod loader a provider implements.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Deserialize, serde::Serialize,
)]
pub enum LoaderKind {
    Fabric,
    LegacyFabric,
    Quilt,
    Forge,
    NeoForge,
    OptiFine,
}

impl LoaderKind {
    /// Every kind this build knows how to name, in the order a picker shows
    /// them.
    pub const ALL: [Self; 6] = [
        Self::Fabric,
        Self::LegacyFabric,
        Self::Quilt,
        Self::Forge,
        Self::NeoForge,
        Self::OptiFine,
    ];

    /// The spelling this build stores in an instance and shows to a user.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fabric => "fabric",
            Self::LegacyFabric => "legacy-fabric",
            Self::Quilt => "quilt",
            Self::Forge => "forge",
            Self::NeoForge => "neoforge",
            Self::OptiFine => "optifine",
        }
    }

    /// The kind `value` names, ignoring case and surrounding space.
    ///
    /// A loader chosen elsewhere — a hand-edited manifest, an import — is read
    /// through this, so an unknown name is `None` rather than a wildcard.
    pub fn parse(value: &str) -> Option<Self> {
        let value = value.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|kind| kind.as_str() == value)
    }
}

impl fmt::Display for LoaderKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Host capabilities a loader adapter declares it needs.
///
/// An adapter states what it requires; Core checks the declaration against
/// what this build can supply before an adapter is used for a catalog query or
/// an installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct LoaderCapabilities(u16);

impl LoaderCapabilities {
    /// Reads metadata from the loader's service.
    pub const METADATA_NETWORK: Self = Self(1 << 0);
    /// Downloads a loader installer archive.
    pub const INSTALLER_DOWNLOAD: Self = Self(1 << 1);
    /// Runs the installer's Java processors.
    pub const INSTALLER_PROCESSOR: Self = Self(1 << 2);
    /// Writes files the profile names outside the version document.
    pub const FILE_WRITE: Self = Self(1 << 3);
    /// Writes the loader's version profile under the version tree.
    pub const PROFILE_WRITE: Self = Self(1 << 4);
    /// No capability at all.
    pub const EMPTY: Self = Self(0);
    /// Every capability the desktop provides.
    pub const ALL: Self = Self::METADATA_NETWORK
        .union(Self::INSTALLER_DOWNLOAD)
        .union(Self::INSTALLER_PROCESSOR)
        .union(Self::FILE_WRITE)
        .union(Self::PROFILE_WRITE);

    /// The union of two declarations.
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Whether every capability in `other` is declared.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Whether no capability is declared.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The capabilities this declaration needs that `provided` does not cover.
    pub const fn uncovered_by(self, provided: Self) -> Self {
        Self(self.0 & !provided.0)
    }

    /// The names of the declared capabilities, for diagnostics.
    pub fn names(self) -> Vec<&'static str> {
        const NAMED: [(LoaderCapabilities, &str); 5] = [
            (LoaderCapabilities::METADATA_NETWORK, "metadata-network"),
            (LoaderCapabilities::INSTALLER_DOWNLOAD, "installer-download"),
            (LoaderCapabilities::INSTALLER_PROCESSOR, "installer-processor"),
            (LoaderCapabilities::FILE_WRITE, "file-write"),
            (LoaderCapabilities::PROFILE_WRITE, "profile-write"),
        ];
        NAMED
            .into_iter()
            .filter(|(capability, _)| self.contains(*capability))
            .map(|(_, name)| name)
            .collect()
    }
}

impl fmt::Display for LoaderCapabilities {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names = self.names();
        if names.is_empty() {
            return formatter.write_str("none");
        }
        formatter.write_str(&names.join(", "))
    }
}

/// One loader version a provider offers for a game version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoaderVersion {
    /// The loader's own version, as its metadata names it.
    pub version: String,
    /// Whether the provider marks it stable; `None` when it does not say.
    /// A provider's API is not obliged to have the concept.
    pub stable: Option<bool>,
}

/// What to install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoaderRequest {
    /// The vanilla version to attach the loader to.
    pub game_version: String,
    /// The loader version to install; `None` asks the provider to choose its
    /// recommended one.
    pub loader_version: Option<String>,
}

/// One library a normalized launch profile names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileLibrary {
    /// The Maven coordinate as the loader writes it.
    pub name: String,
    /// The artifact download URL, when the profile states one.
    pub url: Option<String>,
    /// The path under `libraries/`, when the profile states one.
    pub path: Option<String>,
    /// The published SHA-1, when the profile states one.
    pub sha1: Option<String>,
    /// The published size in bytes, when the profile states one.
    pub size: Option<u64>,
}

/// The loader-independent view of a version document.
///
/// The raw [`LoaderProfile::document`] stays available for the version
/// infrastructure to save verbatim. Business modules read these fields instead
/// of parsing loader JSON themselves.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LaunchProfile {
    /// The main class the loader launches, when the document names one.
    pub main_class: Option<String>,
    /// The vanilla version the document inherits from, when it declares one.
    pub inherits_from: Option<String>,
    /// Unconditional game arguments in document order. Rule-conditioned
    /// arguments remain in the opaque document.
    pub game_arguments: Vec<String>,
    /// Unconditional JVM arguments in document order.
    pub jvm_arguments: Vec<String>,
    /// Libraries the document lists.
    pub libraries: Vec<ProfileLibrary>,
}

/// A loader resolved into what an install needs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoaderProfile {
    /// The managed version id, which becomes a folder under `versions/`.
    pub version_id: String,
    /// The provider's version document, including any inheritance it declares.
    pub document: Vec<u8>,
    /// The normalized view of `document` for callers that do not parse loader JSON.
    pub launch: LaunchProfile,
    /// Installer-only JSON with embedded file references resolved to coordinates.
    pub installer_recipe: Option<Vec<u8>>,
    /// Files the profile refers to that no repository serves, at paths relative
    /// to the game root.
    ///
    /// Most loaders publish their libraries to a Maven repository and this is
    /// empty. A loader whose installer ships artifacts inside itself needs them
    /// on disk before its processors can find them; returning them here keeps
    /// the provider free of filesystem access and the write in one place.
    pub files: Vec<LoaderFile>,
}

/// The profile or installer selected for a loader installation.
#[axlauncher_attributes::compat_scope]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoaderResolution {
    Profile(LoaderProfile),
    Installer {
        primary: LoaderInstaller,
        #[compat(
            reason = "Carry fallback Forge Maven installer coordinate with trailing Minecraft version suffix",
            remove_when = "Historical 4-component Forge builds with trailing game suffixes are dropped"
        )]
        alternate: Option<LoaderInstaller>,
    },
}

/// An installer archive to download before its profile can be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoaderInstaller {
    /// The official installer URL.
    pub url: String,
    /// The SHA-1 published beside the archive, when available.
    pub sha1: Option<String>,
    /// The path under the libraries directory, with `/` separators.
    pub path: String,
}

/// One file a loader's installer places.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoaderFile {
    /// The path under the game root, with `/` separators.
    pub path: String,
    pub bytes: Vec<u8>,
}

/// Why a loader could not be listed or resolved.
#[derive(Debug)]
pub enum LoaderError {
    /// The launcher has no provider for this loader, or the provider does not read installers.
    Unsupported { loader: LoaderKind },
    /// The metadata service could not be reached, or refused the request.
    Unavailable {
        loader: LoaderKind,
        source: FetchError,
    },
    /// The service answered with something that is not a loader listing or
    /// profile.
    Malformed { loader: LoaderKind, reason: String },
    /// The loader publishes no version for this game version.
    NoVersions {
        loader: LoaderKind,
        game_version: String,
    },
    /// The requested loader version is not one the provider offers.
    UnknownVersion { loader: LoaderKind, version: String },
    /// The adapter declares a capability this build cannot supply.
    MissingCapabilities {
        loader: LoaderKind,
        missing: LoaderCapabilities,
    },
}

impl fmt::Display for LoaderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported { loader } => {
                write!(formatter, "this build has no provider for {loader}")
            }
            Self::Unavailable { loader, source } => {
                write!(formatter, "cannot reach {loader}'s metadata: {source}")
            }
            Self::Malformed { loader, reason } => {
                write!(formatter, "{loader} answered with {reason}")
            }
            Self::NoVersions {
                loader,
                game_version,
            } => write!(
                formatter,
                "{loader} has no version for Minecraft {game_version}"
            ),
            Self::UnknownVersion { loader, version } => {
                write!(formatter, "{loader} {version} is not offered")
            }
            Self::MissingCapabilities { loader, missing } => {
                write!(formatter, "{loader} requires unavailable capabilities: {missing}")
            }
        }
    }
}

impl std::error::Error for LoaderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Unavailable { source, .. } => Some(source),
            Self::Unsupported { .. }
            | Self::Malformed { .. }
            | Self::NoVersions { .. }
            | Self::UnknownVersion { .. }
            | Self::MissingCapabilities { .. } => None,
        }
    }
}

/// Loader versions and profiles from a loader's metadata service.
///
/// A picker can list versions before resolving one. A pinned resolution
/// can use a profile endpoint or installer checksum directly.
pub trait ModLoader {
    /// Which loader this provider installs.
    fn kind(&self) -> LoaderKind;

    /// The host capabilities this adapter declares it needs.
    fn capabilities(&self) -> LoaderCapabilities;

    /// The loader versions offered for `game_version`, newest first.
    ///
    /// No version for that game version is [`LoaderError::NoVersions`], not an
    /// empty list: "this loader does not support 1.5.2" and "the request
    /// succeeded and there is nothing to show" lead a caller to different
    /// messages.
    fn versions(
        &self,
        game_version: &str,
    ) -> impl Future<Output = Result<Vec<LoaderVersion>, LoaderError>>;

    /// Resolves a loader into a profile or the installer that contains it.
    fn resolve(
        &self,
        request: LoaderRequest,
    ) -> impl Future<Output = Result<LoaderResolution, LoaderError>>;

    /// Reads an installer this provider resolved into the profile an install writes.
    fn installer_profile(
        &self,
        installer: &[u8],
        game_version: &str,
    ) -> Result<LoaderProfile, LoaderError>;
}

#[cfg(test)]
#[path = "../../../../tests/backend/contracts/spi/src/loader.rs"]
mod tests;
