// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fs::{self, DirEntry};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use axlauncher_storage::{DataDir, DataPath, ManagedFile, write_atomic};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::AiError;
use crate::model::{Index, ProviderDocument};
use crate::validation::{parse_index, parse_provider, validate_digest, validate_provider_id};

const MANIFEST_SCHEMA: u32 = 1;
const SOURCE: &str = "https://models.dev/experimental/v2.0/";
const INDEX_PREFIX: &str = "index-";
const JSON_SUFFIX: &str = ".json";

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

    pub(crate) fn total_bytes(&self) -> u64 {
        let index = self.index.as_ref().map_or(0, |artifact| artifact.bytes);
        let providers: u64 = self.providers.values().map(|artifact| artifact.bytes).sum();
        index + providers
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

    pub(crate) fn lock_path(&self) -> PathBuf {
        ManagedFile::AiServerLock.path(&self.root)
    }

    fn manifest_path(&self) -> PathBuf {
        ManagedFile::AiServerManifest.path(&self.root)
    }

    fn index_path(&self, digest: &str) -> Result<PathBuf, AiError> {
        validate_digest(digest)?;
        Ok(ManagedFile::AiServerIndex(digest).path(&self.root))
    }

    fn provider_path(&self, id: &str, digest: &str) -> Result<PathBuf, AiError> {
        validate_provider_id(id)?;
        validate_digest(digest)?;
        Ok(ManagedFile::AiServerProvider(id, digest).path(&self.root))
    }

    pub(crate) fn read_manifest(&self) -> Result<Manifest, AiError> {
        match fs::read(self.manifest_path()) {
            Ok(bytes) => decode_manifest(&bytes),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Manifest::empty()),
            Err(error) => Err(AiError::Cache(format!("read manifest: {error}"))),
        }
    }

    pub(crate) fn write_manifest(&self, manifest: &Manifest) -> Result<(), AiError> {
        let bytes = serde_json::to_vec_pretty(manifest)
            .map_err(|error| AiError::Cache(format!("encode manifest: {error}")))?;
        write_atomic(&self.manifest_path(), &bytes)
            .map_err(|error| AiError::Cache(format!("write manifest: {error}")))
    }

    pub(crate) fn write_index(&self, digest: &str, bytes: &[u8]) -> Result<(), AiError> {
        let path = self.index_path(digest)?;
        write_atomic(&path, bytes).map_err(|error| AiError::Cache(format!("write index: {error}")))
    }

    pub(crate) fn write_provider(
        &self,
        id: &str,
        digest: &str,
        bytes: &[u8],
    ) -> Result<(), AiError> {
        let path = self.provider_path(id, digest)?;
        write_atomic(&path, bytes)
            .map_err(|error| AiError::Cache(format!("write provider '{id}': {error}")))
    }

    pub(crate) fn remove_index(&self, digest: &str) -> Result<(), AiError> {
        let path = self.index_path(digest)?;
        remove_if_exists(&path)
            .map_err(|error| AiError::Cache(format!("remove index artifact: {error}")))
    }

    pub(crate) fn remove_provider(&self, id: &str, digest: &str) -> Result<(), AiError> {
        let path = self.provider_path(id, digest)?;
        remove_if_exists(&path)
            .map_err(|error| AiError::Cache(format!("remove provider '{id}' artifact: {error}")))
    }

    pub(crate) fn prune_unreferenced(&self, manifest: &Manifest) -> Result<(), AiError> {
        let mut errors = Vec::new();
        if let Err(error) = self.prune_index_files(manifest, &mut errors) {
            errors.push(error.to_string());
        }
        if let Err(error) = self.prune_provider_files(manifest, &mut errors) {
            errors.push(error.to_string());
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(AiError::Cache(format!(
                "prune stale cache files: {}",
                errors.join("; ")
            )))
        }
    }

    fn prune_index_files(
        &self,
        manifest: &Manifest,
        errors: &mut Vec<String>,
    ) -> Result<(), AiError> {
        let keep = manifest
            .index
            .as_ref()
            .map(|artifact| self.index_path(&artifact.sha256))
            .transpose()?
            .and_then(|path| path.file_name().map(OsStr::to_os_string));
        let entries = fs::read_dir(&self.root)
            .map_err(|error| AiError::Cache(format!("scan index cache: {error}")))?;
        errors.extend(entries.filter_map(|entry| {
            entry
                .map_err(|error| AiError::Cache(format!("scan index cache: {error}")))
                .and_then(|entry| prune_index_entry(entry, keep.as_deref()))
                .err()
                .map(|error| error.to_string())
        }));
        Ok(())
    }

    fn prune_provider_files(
        &self,
        manifest: &Manifest,
        errors: &mut Vec<String>,
    ) -> Result<(), AiError> {
        let mut keep = BTreeSet::new();
        for (id, artifact) in &manifest.providers {
            let path = self.provider_path(id, &artifact.sha256)?;
            keep.extend(path.file_name().map(OsStr::to_os_string));
        }
        let directory = ManagedFile::AiServerProviders.path(&self.root);
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(AiError::Cache(format!("scan provider cache: {error}"))),
        };
        errors.extend(entries.filter_map(|entry| {
            entry
                .map_err(|error| AiError::Cache(format!("scan provider cache: {error}")))
                .and_then(|entry| prune_provider_entry(entry, &keep))
                .err()
                .map(|error| error.to_string())
        }));
        Ok(())
    }

    pub(crate) fn read_index(&self) -> Result<(Index, Manifest), AiError> {
        let manifest = self.read_manifest()?;
        let index = self.read_index_with(&manifest)?;
        Ok((index, manifest))
    }

    pub(crate) fn read_index_with(&self, manifest: &Manifest) -> Result<Index, AiError> {
        let artifact = manifest.index.as_ref().ok_or(AiError::IndexUnavailable)?;
        let path = self.index_path(&artifact.sha256)?;
        let bytes = read_artifact(&path, "index")?;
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
        let artifact = manifest
            .providers
            .get(id)
            .ok_or_else(|| AiError::ProviderNotCached(id.to_owned()))?;
        let path = self.provider_path(id, &artifact.sha256)?;
        let bytes = read_artifact(&path, &format!("provider '{id}'"))?;
        verify_artifact(&bytes, artifact.bytes, &artifact.sha256, id)?;
        parse_provider(&bytes, id)
    }

    pub(crate) fn provider_is_cached(
        &self,
        id: &str,
        manifest: &Manifest,
    ) -> Result<bool, AiError> {
        let Some(artifact) = manifest.providers.get(id) else {
            return Ok(false);
        };
        let path = self.provider_path(id, &artifact.sha256)?;
        let metadata = match fs::metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(AiError::Cache(format!("cached provider '{id}' is missing")));
            }
            Err(error) => {
                return Err(AiError::Cache(format!(
                    "read provider '{id}' metadata: {error}"
                )));
            }
        };
        if metadata.len() != artifact.bytes {
            return Err(AiError::Cache(format!(
                "cached provider '{id}' size does not match the manifest"
            )));
        }
        Ok(true)
    }
}

fn prune_index_entry(entry: DirEntry, keep: Option<&OsStr>) -> Result<(), AiError> {
    if !entry
        .file_type()
        .map_err(|error| AiError::Cache(format!("scan index cache: {error}")))?
        .is_file()
    {
        return Ok(());
    }
    let name = entry.file_name();
    let Some(text) = name.to_str() else {
        return Ok(());
    };
    if !(text.starts_with(INDEX_PREFIX) && text.ends_with(JSON_SUFFIX)) {
        return Ok(());
    }
    if keep == Some(name.as_os_str()) {
        return Ok(());
    }
    remove_if_exists(&entry.path())
        .map_err(|error| AiError::Cache(format!("remove stale index artifact: {error}")))
}

fn prune_provider_entry(entry: DirEntry, keep: &BTreeSet<OsString>) -> Result<(), AiError> {
    if !entry
        .file_type()
        .map_err(|error| AiError::Cache(format!("scan provider cache: {error}")))?
        .is_file()
    {
        return Ok(());
    }
    if keep.contains(&entry.file_name()) {
        return Ok(());
    }
    remove_if_exists(&entry.path())
        .map_err(|error| AiError::Cache(format!("remove stale provider artifact: {error}")))
}

fn read_artifact(path: &Path, label: &str) -> Result<Vec<u8>, AiError> {
    fs::read(path).map_err(|error| AiError::Cache(format!("read {label}: {error}")))
}

fn remove_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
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
