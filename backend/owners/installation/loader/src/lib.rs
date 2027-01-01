// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_domain::minecraft_version::VersionDocument;
use axlauncher_mc_version::is_path_safe_version;
use axlauncher_network_spi::{FetchError, FetchKind, Network};
use axlauncher_spi::{
    LoaderCapabilities, LoaderError, LoaderKind, LoaderProfile, LoaderRequest, LoaderResolution,
    LoaderVersion, ModLoader,
};
use serde::Deserialize;

mod forge;
mod installer;
mod library;
mod maven_metadata;
mod neoforge;
pub mod optifine;
mod profile;
mod providers;
pub use profile::native_version_document;
pub use providers::{capabilities, installer_candidates, provider, supported_kinds};

const BAD_REQUEST: u16 = 400;
const NOT_FOUND: u16 = 404;

const FABRIC_META: &str = "https://meta.fabricmc.net/v2";

const LEGACY_FABRIC_META: &str = "https://meta.legacyfabric.net/v2";

const QUILT_META: &str = "https://meta.quiltmc.org/v3";

#[derive(Debug, Clone)]
struct LoaderApi<N: Network> {
    network: N,
    kind: LoaderKind,
    base: &'static str,
}

impl<N: Network> LoaderApi<N> {
    pub fn fabric(network: N) -> Self {
        Self {
            network,
            kind: LoaderKind::Fabric,
            base: FABRIC_META,
        }
    }

    pub fn legacy_fabric(network: N) -> Self {
        Self {
            network,
            kind: LoaderKind::LegacyFabric,
            base: LEGACY_FABRIC_META,
        }
    }

    pub fn quilt(network: N) -> Self {
        Self {
            network,
            kind: LoaderKind::Quilt,
            base: QUILT_META,
        }
    }

    fn versions_url(&self, game_version: &str) -> String {
        format!("{}/versions/loader/{game_version}", self.base)
    }

    fn profile_url(&self, game_version: &str, loader_version: &str) -> String {
        format!(
            "{}/versions/loader/{game_version}/{loader_version}/profile/json",
            self.base
        )
    }

    fn parse_versions(
        &self,
        game_version: &str,
        response: Result<Vec<u8>, FetchError>,
    ) -> Result<Vec<LoaderVersion>, LoaderError> {
        let no_versions = || LoaderError::NoVersions {
            loader: self.kind,
            game_version: game_version.into(),
        };
        let bytes = match response {
            Ok(bytes) => bytes,
            Err(FetchError::Rejected { body, .. }) if is_empty_listing(&body) => {
                return Err(no_versions());
            }
            Err(source) => {
                return Err(LoaderError::Unavailable {
                    loader: self.kind,
                    source,
                });
            }
        };
        let entries: Vec<Entry> =
            serde_json::from_slice(&bytes).map_err(|error| LoaderError::Malformed {
                loader: self.kind,
                reason: format!("a listing that does not parse: {error}"),
            })?;
        if entries.is_empty() {
            return Err(no_versions());
        }
        Ok(entries
            .into_iter()
            .map(|entry| LoaderVersion {
                version: entry.loader.version,
                stable: entry.loader.stable,
            })
            .collect())
    }

    async fn recommended_version(&self, game: &str) -> Result<String, LoaderError> {
        let offers = self.versions(game).await?;
        Ok(recommended(&offers).version.clone())
    }

    fn unknown_version(&self, version: &str) -> LoaderError {
        LoaderError::UnknownVersion {
            loader: self.kind,
            version: version.to_owned(),
        }
    }

    fn parse_profile(
        &self,
        game_version: &str,
        chosen: &str,
        response: Result<Vec<u8>, FetchError>,
    ) -> Result<(ProfileHead, Vec<u8>), LoaderError> {
        let bytes = match response {
            Ok(bytes) => bytes,
            Err(FetchError::Rejected {
                status: BAD_REQUEST | NOT_FOUND,
                ..
            }) => return Err(self.unknown_version(chosen)),
            Err(source) => {
                return Err(LoaderError::Unavailable {
                    loader: self.kind,
                    source,
                });
            }
        };
        let head: ProfileHead =
            serde_json::from_slice(&bytes).map_err(|error| LoaderError::Malformed {
                loader: self.kind,
                reason: format!("a profile that does not parse: {error}"),
            })?;
        if head.id.trim().is_empty() {
            return Err(LoaderError::Malformed {
                loader: self.kind,
                reason: "a profile without an id".into(),
            });
        }
        if head.inherits_from.as_deref() != Some(game_version) {
            return Err(LoaderError::Malformed {
                loader: self.kind,
                reason: format!(
                    "a profile for {} that does not extend it",
                    head.inherits_from.as_deref().unwrap_or("nothing")
                ),
            });
        }
        Ok((head, bytes))
    }
}

#[derive(Deserialize)]
struct Entry {
    loader: Tag,
}

#[derive(Deserialize)]
struct Tag {
    version: String,
    #[serde(default)]
    stable: Option<bool>,
}

#[derive(Deserialize)]
struct ProfileHead {
    id: String,
    #[serde(rename = "inheritsFrom")]
    inherits_from: Option<String>,
}

impl<N: Network> ModLoader for LoaderApi<N> {
    fn kind(&self) -> LoaderKind {
        self.kind
    }

    fn capabilities(&self) -> LoaderCapabilities {
        LoaderCapabilities::METADATA_NETWORK.union(LoaderCapabilities::PROFILE_WRITE)
    }

    async fn versions(&self, game_version: &str) -> Result<Vec<LoaderVersion>, LoaderError> {
        let url = self.versions_url(game_version);
        self.network
            .fetch_with(&url, FetchKind::UnverifiedMetadata, |response| {
                self.parse_versions(game_version, response)
            })
            .await
    }

    async fn resolve(&self, request: LoaderRequest) -> Result<LoaderResolution, LoaderError> {
        let chosen = match request.loader_version {
            Some(version) if is_path_safe_version(&version) => version,
            Some(version) => return Err(self.unknown_version(&version)),
            None => self.recommended_version(&request.game_version).await?,
        };

        let url = self.profile_url(&request.game_version, &chosen);
        let (head, bytes) = self
            .network
            .fetch_with(&url, FetchKind::UnverifiedMetadata, |response| {
                self.parse_profile(&request.game_version, &chosen, response)
            })
            .await?;

        let (version_id, document) = if self.kind == LoaderKind::LegacyFabric {
            finalize_legacy_fabric_profile(self.kind, &head.id, bytes)?
        } else {
            (format!("{}-{chosen}", request.game_version), bytes)
        };
        let launch = profile::launch(self.kind, &document)?;
        Ok(LoaderResolution::Profile(Box::new(LoaderProfile {
            version_id,
            document: VersionDocument::new(document),
            launch,
            files: Vec::new(),
        })))
    }

    fn installer_profile(&self, _: &[u8], _: &str) -> Result<LoaderProfile, LoaderError> {
        Err(LoaderError::Unsupported {
            loader: self.kind(),
        })
    }
}

fn recommended(offers: &[LoaderVersion]) -> &LoaderVersion {
    offers
        .iter()
        .find(|offer| offer.stable == Some(true))
        .unwrap_or(&offers[0])
}

fn is_empty_listing(body: &[u8]) -> bool {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(body) else {
        return false;
    };
    value.as_array().is_some_and(|entries| entries.is_empty())
}

#[axlauncher_attributes::compat(
    reason = "Legacy Fabric profiles reuse Fabric's fabric-loader-* version ID prefix and omit downloads.classifiers on legacy natives entries",
    remove_when = "Legacy Fabric support is dropped or upstream profiles emit distinct IDs and explicit classifier downloads"
)]
fn finalize_legacy_fabric_profile(
    kind: LoaderKind,
    head_id: &str,
    bytes: Vec<u8>,
) -> Result<(String, Vec<u8>), LoaderError> {
    Ok((
        format!("legacy-{head_id}"),
        library::fill_native_classifiers(kind, bytes)?,
    ))
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/installation/loader/src/lib.rs"]
mod tests;
