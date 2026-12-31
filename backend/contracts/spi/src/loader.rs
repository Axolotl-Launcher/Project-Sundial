// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fmt;
use std::future::Future;

use axlauncher_domain::minecraft_version::VersionDocument;
use axlauncher_network_spi::FetchError;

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
    pub const ALL: [Self; 6] = [
        Self::Fabric,
        Self::LegacyFabric,
        Self::Quilt,
        Self::Forge,
        Self::NeoForge,
        Self::OptiFine,
    ];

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

    pub fn parse(value: &str) -> Option<Self> {
        let value = value.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|kind| kind.as_str() == value)
    }

    pub const ADJUNCTS: [Self; 1] = [Self::OptiFine];

    // no-trace: pure capability query, no I/O
    pub fn is_adjunct(self) -> bool {
        Self::ADJUNCTS.contains(&self)
    }

    // no-trace: pure compatibility query, no I/O
    pub fn supports_adjunct(self, adjunct: Self) -> bool {
        match adjunct {
            Self::OptiFine => matches!(
                self,
                Self::Forge | Self::NeoForge | Self::Fabric | Self::LegacyFabric
            ),
            _ => false,
        }
    }

    // no-trace: pure compatibility query, no I/O
    pub fn optifabric_required(self, adjunct: Self) -> bool {
        matches!(
            (self, adjunct),
            (Self::Fabric | Self::LegacyFabric, Self::OptiFine)
        )
    }
}

impl fmt::Display for LoaderKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct LoaderCapabilities(u16);

impl LoaderCapabilities {
    pub const METADATA_NETWORK: Self = Self(1 << 0);
    pub const INSTALLER_DOWNLOAD: Self = Self(1 << 1);
    pub const INSTALLER_PROCESSOR: Self = Self(1 << 2);
    pub const FILE_WRITE: Self = Self(1 << 3);
    pub const PROFILE_WRITE: Self = Self(1 << 4);
    pub const EMPTY: Self = Self(0);
    pub const ALL: Self = Self::METADATA_NETWORK
        .union(Self::INSTALLER_DOWNLOAD)
        .union(Self::INSTALLER_PROCESSOR)
        .union(Self::FILE_WRITE)
        .union(Self::PROFILE_WRITE);

    // no-trace: const capability bit operation; no I/O or span context.
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    // no-trace: const capability bit operation; no I/O or span context.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    // no-trace: const capability bit operation; no I/O or span context.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    // no-trace: const capability bit operation; no I/O or span context.
    pub const fn uncovered_by(self, provided: Self) -> Self {
        Self(self.0 & !provided.0)
    }

    fn names(self) -> impl Iterator<Item = &'static str> {
        const NAMED: [(LoaderCapabilities, &str); 5] = [
            (LoaderCapabilities::METADATA_NETWORK, "metadata-network"),
            (LoaderCapabilities::INSTALLER_DOWNLOAD, "installer-download"),
            (
                LoaderCapabilities::INSTALLER_PROCESSOR,
                "installer-processor",
            ),
            (LoaderCapabilities::FILE_WRITE, "file-write"),
            (LoaderCapabilities::PROFILE_WRITE, "profile-write"),
        ];
        NAMED
            .into_iter()
            .filter(move |(capability, _)| self.contains(*capability))
            .map(|(_, name)| name)
    }
}

impl fmt::Display for LoaderCapabilities {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut names = self.names();
        let Some(first) = names.next() else {
            return formatter.write_str("none");
        };
        formatter.write_str(first)?;
        for name in names {
            write!(formatter, ", {name}")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoaderVersion {
    pub version: String,
    pub stable: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdjunctLoader {
    pub kind: LoaderKind,
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoaderRequest {
    pub game_version: String,
    pub loader_version: Option<String>,
}

pub use axlauncher_domain::minecraft_version::LaunchProfile;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoaderProfile {
    pub version_id: String,
    pub document: VersionDocument,
    pub launch: LaunchProfile,
    pub files: Vec<LoaderFile>,
}

#[axlauncher_attributes::compat_scope]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoaderResolution {
    Profile(Box<LoaderProfile>),
    Installer {
        primary: LoaderInstaller,
        #[compat(
            reason = "Carry fallback Forge Maven installer coordinate with trailing Minecraft version suffix",
            remove_when = "Historical 4-component Forge builds with trailing game suffixes are dropped"
        )]
        alternate: Option<LoaderInstaller>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoaderInstaller {
    pub url: String,
    pub sha1: Option<String>,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoaderFile {
    pub path: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug)]
pub enum LoaderError {
    Unsupported {
        loader: LoaderKind,
    },
    Unavailable {
        loader: LoaderKind,
        source: FetchError,
    },
    Malformed {
        loader: LoaderKind,
        reason: String,
    },
    NoVersions {
        loader: LoaderKind,
        game_version: String,
    },
    UnknownVersion {
        loader: LoaderKind,
        version: String,
    },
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
                write!(
                    formatter,
                    "{loader} requires unavailable capabilities: {missing}"
                )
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

pub trait ModLoader {
    fn kind(&self) -> LoaderKind;

    fn capabilities(&self) -> LoaderCapabilities;

    fn versions(
        &self,
        game_version: &str,
    ) -> impl Future<Output = Result<Vec<LoaderVersion>, LoaderError>>;

    fn resolve(
        &self,
        request: LoaderRequest,
    ) -> impl Future<Output = Result<LoaderResolution, LoaderError>>;

    fn installer_profile(
        &self,
        installer: &[u8],
        game_version: &str,
    ) -> Result<LoaderProfile, LoaderError>;
}

#[cfg(test)]
#[path = "../../../../tests/backend/contracts/spi/src/loader.rs"]
mod tests;
