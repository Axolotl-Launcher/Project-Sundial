// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use axlauncher_storage::{DataDir, DataPath, ManagedFile, write_atomic};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::AiError;
use crate::model::{Index, ProviderDocument};
use crate::validation::{parse_index, parse_provider, validate_provider_id};

const MANIFEST_SCHEMA: u32 = 1;
const SOURCE: &str = "https://models.dev/experimental/v2.0/";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Artifact {
    pub fetched_at: u64,
    pub sha256: String,
    pub bytes: u64,
    #[serde(default)]
    pub version: Option<u32>,
    #[serde(default)]
    pub upstream_hash: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ProviderArtifact {
    pub fetched_at: u64,
    pub sha256: String,
    pub bytes: u64,
    #[serde(default)]
    pub upstream_hash: Option<String>,
    #[serde(default)]
    pub model_count: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Manifest {
    pub schema: u32,
    pub source: String,
    #[serde(default)]
    pub index: Option<Artifact>,
    #[serde(default)]
    pub providers: BTreeMap<String, ProviderArtifact>,
}

impl Manifest {
    fn empty() -> Self {
        Self {
            schema: MANIFEST_SCHEMA,
            source: SOURCE.to_owned(),
            index: None,
            providers: BTreeMap::new(),
        }
    }
}

pub(crate) struct CacheStore {
    root: PathBuf,
}

impl CacheStore {
    pub(crate) fn new(data: &DataDir) -> Self {
        Self {
            root: data.path(DataPath::AiServer).to_path_buf(),
        }
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    fn manifest_path(&self) -> PathBuf {
        ManagedFile::AiServerManifest.path(&self.root)
    }

    fn index_path(&self) -> PathBuf {
        ManagedFile::AiServerIndex.path(&self.root)
    }

    fn provider_path(&self, id: &str) -> Result<PathBuf, AiError> {
        validate_provider_id(id)?;
        Ok(ManagedFile::AiServerProvider(id).path(&self.root))
    }

    pub(crate) fn read_manifest(&self) -> Result<Manifest, AiError> {
        match fs::read(self.manifest_path()) {
            Ok(bytes) => decode_manifest(&bytes),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Manifest::empty()),
            Err(error) => Err(AiError::Cache(format!("read manifest: {error}"))),
        }
    }

    pub(crate) fn manifest_for_update(&self) -> Manifest {
        self.read_manifest().unwrap_or_else(|_| Manifest::empty())
    }

    pub(crate) fn write_manifest(&self, manifest: &Manifest) -> Result<(), AiError> {
        let bytes = serde_json::to_vec_pretty(manifest)
            .map_err(|error| AiError::Cache(format!("encode manifest: {error}")))?;
        write_atomic(&self.manifest_path(), &bytes)
            .map_err(|error| AiError::Cache(format!("write manifest: {error}")))
    }

    pub(crate) fn write_index(&self, bytes: &[u8]) -> Result<(), AiError> {
        write_atomic(&self.index_path(), bytes)
            .map_err(|error| AiError::Cache(format!("write index: {error}")))
    }

    pub(crate) fn write_provider(&self, id: &str, bytes: &[u8]) -> Result<(), AiError> {
        let path = self.provider_path(id)?;
        write_atomic(&path, bytes)
            .map_err(|error| AiError::Cache(format!("write provider '{id}': {error}")))
    }

    pub(crate) fn read_index(&self) -> Result<(Index, Manifest), AiError> {
        let manifest = self.read_manifest()?;
        let index = self.read_index_with(&manifest)?;
        Ok((index, manifest))
    }

    pub(crate) fn read_index_with(&self, manifest: &Manifest) -> Result<Index, AiError> {
        let artifact = manifest.index.as_ref().ok_or(AiError::IndexUnavailable)?;
        let path = self.index_path();
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(AiError::IndexUnavailable);
            }
            Err(error) => return Err(AiError::Cache(format!("read index: {error}"))),
        };
        verify_artifact(&bytes, artifact.bytes, &artifact.sha256, "index")?;
        let index = parse_index(&bytes)?;
        if artifact
            .version
            .is_some_and(|version| version != index.version)
        {
            return Err(AiError::Cache(
                "index version does not match the cache manifest".into(),
            ));
        }
        Ok(index)
    }

    pub(crate) fn read_provider(
        &self,
        id: &str,
        manifest: &Manifest,
    ) -> Result<ProviderDocument, AiError> {
        let path = self.provider_path(id)?;
        let artifact = manifest
            .providers
            .get(id)
            .ok_or_else(|| AiError::ProviderNotCached(id.to_owned()))?;
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(AiError::ProviderNotCached(id.to_owned()));
            }
            Err(error) => {
                return Err(AiError::Cache(format!("read provider '{id}': {error}")));
            }
        };
        verify_artifact(&bytes, artifact.bytes, &artifact.sha256, id)?;
        parse_provider(&bytes, id)
    }

    pub(crate) fn provider_file_present(&self, id: &str, manifest: &Manifest) -> bool {
        let Some(artifact) = manifest.providers.get(id) else {
            return false;
        };
        let Ok(path) = self.provider_path(id) else {
            return false;
        };
        fs::metadata(path)
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() == artifact.bytes)
    }
}

fn decode_manifest(bytes: &[u8]) -> Result<Manifest, AiError> {
    let manifest: Manifest = serde_json::from_slice(bytes)
        .map_err(|error| AiError::Cache(format!("invalid manifest JSON: {error}")))?;
    if manifest.schema != MANIFEST_SCHEMA {
        return Err(AiError::Cache(format!(
            "unsupported manifest schema {}",
            manifest.schema
        )));
    }
    Ok(manifest)
}

fn verify_artifact(
    bytes: &[u8],
    expected_bytes: u64,
    expected_sha: &str,
    label: &str,
) -> Result<(), AiError> {
    if bytes.len() as u64 != expected_bytes {
        return Err(AiError::Cache(format!(
            "cached {label} size does not match the manifest"
        )));
    }
    if sha256_hex(bytes) != expected_sha {
        return Err(AiError::Cache(format!(
            "cached {label} failed its SHA-256 check"
        )));
    }
    Ok(())
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub(crate) fn now_unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/content/ai_server/src/store.rs"]
mod tests;
