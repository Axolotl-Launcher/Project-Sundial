// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_network_spi::{DownloadBody, DownloadProtocol, Network};
use futures::stream::{self, StreamExt};

use super::{
    AiServer, CacheMode, ProviderFlightCleanup, REFRESH_CONCURRENCY, artifact_is_current,
    total_models,
};
use crate::error::AiError;
use crate::model::{Index, ProviderSummary};
use crate::store::{Artifact, Manifest, ProviderArtifact, now_unix_seconds, sha256_hex};
use crate::types::{BatchReport, IndexRefresh, ProviderFailure, ProviderRefresh, RefreshOutcome};
use crate::validation::{
    MAX_CACHE_BYTES, MAX_INDEX_BYTES, MAX_PROVIDER_BYTES, parse_index, parse_provider,
    validate_provider_id,
};
use crate::{INDEX_URL, PROVIDERS_URL};

struct IndexPublication<'a> {
    bytes: &'a [u8],
    sha256: &'a str,
    fetched_at: u64,
    index: &'a Index,
}

impl<N: Network + Sync> AiServer<N> {
    /// Fetches and validates the models.dev index. Concurrent calls coalesce.
    pub async fn refresh_index(&self) -> Result<IndexRefresh, AiError> {
        self.refresh_index_with(&self.network).await
    }

    /// Fetches the index through `network`, applying current caller settings.
    pub async fn refresh_index_with(&self, network: &N) -> Result<IndexRefresh, AiError> {
        let before = self.index_generation();
        let _flight = self.index_flight.lock().await;
        if self.index_generation() != before {
            return Ok(self.coalesced_index_refresh());
        }

        let bytes = self
            .fetch_bytes(network, INDEX_URL, MAX_INDEX_BYTES)
            .await?;
        let index = parse_index(&bytes)?;
        let fetched_at = now_unix_seconds();
        let sha256 = sha256_hex(&bytes);
        let version = index.version;
        let providers = index.providers.len();
        let models = total_models(&index);
        self.commit_index(IndexPublication {
            bytes: &bytes,
            sha256: &sha256,
            fetched_at,
            index: &index,
        })?;
        self.bump_index_generation();
        Ok(IndexRefresh {
            outcome: RefreshOutcome::Refreshed,
            version: Some(version),
            providers,
            models,
            fetched_at: Some(fetched_at),
        })
    }

    fn commit_index(&self, publication: IndexPublication<'_>) -> Result<(), AiError> {
        let _write = self.cache_access(CacheMode::Write)?;
        let mut next = self.store.read_manifest()?;
        let previous_index = next.index.as_ref().map(|artifact| artifact.sha256.clone());
        next.source = INDEX_URL.to_owned();
        next.providers
            .retain(|id, _| publication.index.providers.contains_key(id));
        next.index = Some(Artifact {
            fetched_at: publication.fetched_at,
            sha256: publication.sha256.to_owned(),
            bytes: publication.bytes.len() as u64,
            version: Some(publication.index.version),
            upstream_hash: None,
        });
        ensure_cache_budget(&next)?;
        self.store
            .write_index(publication.sha256, publication.bytes)?;
        if let Err(error) = self.store.write_manifest(&next) {
            return Err(self.index_rollback(error, previous_index.as_deref(), publication.sha256));
        }
        if let Err(error) = self.store.prune_unreferenced(&next) {
            tracing::warn!(%error, "AI catalog cache pruning incomplete after index publication");
        }
        Ok(())
    }

    fn index_rollback(&self, error: AiError, previous: Option<&str>, sha256: &str) -> AiError {
        let cleanup = if previous == Some(sha256) {
            Ok(())
        } else {
            self.store.remove_index(sha256)
        };
        publication_error(error, cleanup)
    }

    fn coalesced_index_refresh(&self) -> IndexRefresh {
        let status = self.status();
        IndexRefresh {
            outcome: RefreshOutcome::Coalesced,
            version: status.index.as_ref().map(|index| index.version),
            providers: status.total_providers,
            models: status.total_models,
            fetched_at: status.index.as_ref().map(|index| index.fetched_at),
        }
    }

    /// Fetches one provider shard unless its cached content matches the index hash.
    pub async fn refresh_provider(&self, id: &str) -> Result<ProviderRefresh, AiError> {
        self.refresh_provider_with(&self.network, id).await
    }

    /// Fetches one provider shard through `network`.
    pub async fn refresh_provider_with(
        &self,
        network: &N,
        id: &str,
    ) -> Result<ProviderRefresh, AiError> {
        let id = id.trim();
        validate_provider_id(id)?;
        let before = self.provider_generation(id);
        let flight = self.provider_flight(id);
        let _cleanup = ProviderFlightCleanup {
            flights: &self.provider_flights,
            id,
            flight: &flight,
        };
        let _flight = flight.lock().await;
        if self.provider_generation(id) != before {
            return Ok(provider_refresh(id, None, RefreshOutcome::Coalesced));
        }

        let (summary, current) = {
            let _read = self.cache_access(CacheMode::Read)?;
            let (index, manifest) = self.store.read_index()?;
            let summary = index
                .providers
                .get(id)
                .ok_or_else(|| AiError::UnknownProvider(id.to_owned()))?
                .clone();
            let current = self.cached_provider_is_current(id, &summary, &manifest);
            (summary, current)
        };
        if current {
            return Ok(provider_refresh(
                id,
                summary.model_count,
                RefreshOutcome::Unchanged,
            ));
        }

        let bytes = self.fetch_provider_bytes(network, id, &summary).await?;
        let document = parse_provider(&bytes, id)?;
        let model_count = document.models.len();
        self.commit_provider(id, &summary, &bytes, model_count)?;
        self.bump_provider_generation(id);
        Ok(provider_refresh(
            id,
            Some(model_count as u64),
            RefreshOutcome::Refreshed,
        ))
    }

    async fn fetch_provider_bytes(
        &self,
        network: &N,
        id: &str,
        summary: &ProviderSummary,
    ) -> Result<Vec<u8>, AiError> {
        let url = format!("{PROVIDERS_URL}{id}.json");
        let bytes = self.fetch_bytes(network, &url, MAX_PROVIDER_BYTES).await?;
        verify_provider_size(id, &bytes, summary.bytes)?;
        verify_provider_hash(id, &bytes, summary.hash.as_deref())?;
        Ok(bytes)
    }

    async fn fetch_bytes(&self, network: &N, url: &str, limit: usize) -> Result<Vec<u8>, AiError> {
        let generation = std::sync::OnceLock::new();
        let response = network
            .open_attempt::<AiError>(url, DownloadProtocol::Automatic, None, &generation, async {
                Ok::<(), AiError>(())
            })
            .await?;
        if response.length.is_some_and(|length| length > limit as u64) {
            return Err(response_too_large(limit));
        }
        let mut body = response.body;
        let mut bytes = Vec::new();
        while let Some(chunk) = body.next_chunk().await? {
            append_chunk(&mut bytes, &chunk, limit)?;
        }
        Ok(bytes)
    }

    fn commit_provider(
        &self,
        id: &str,
        summary: &ProviderSummary,
        bytes: &[u8],
        model_count: usize,
    ) -> Result<(), AiError> {
        let sha256 = sha256_hex(bytes);
        let _write = self.cache_access(CacheMode::Write)?;
        let mut next = self.store.read_manifest()?;
        let index = self.store.read_index_with(&next)?;
        let current_summary = index
            .providers
            .get(id)
            .ok_or_else(|| AiError::ProviderChanged(id.to_owned()))?;
        if !same_provider_summary(current_summary, summary) {
            return Err(AiError::ProviderChanged(id.to_owned()));
        }
        let previous = next.providers.get(id).cloned();
        let artifact = ProviderArtifact {
            fetched_at: now_unix_seconds(),
            sha256: sha256.clone(),
            bytes: bytes.len() as u64,
            upstream_hash: summary.hash.clone(),
            model_count: Some(model_count as u64),
        };
        next.providers.insert(id.to_owned(), artifact);
        ensure_cache_budget(&next)?;
        self.store.write_provider(id, &sha256, bytes)?;
        if let Err(error) = self.store.write_manifest(&next) {
            return Err(self.provider_rollback(error, previous.as_ref(), id, &sha256));
        }
        if let Err(error) = self.store.prune_unreferenced(&next) {
            tracing::warn!(%error, provider = id, "AI catalog cache pruning incomplete after provider publication");
        }
        Ok(())
    }

    fn provider_rollback(
        &self,
        error: AiError,
        previous: Option<&ProviderArtifact>,
        id: &str,
        sha256: &str,
    ) -> AiError {
        let cleanup = if previous.is_none_or(|old| old.sha256 != sha256) {
            self.store.remove_provider(id, sha256)
        } else {
            Ok(())
        };
        publication_error(error, cleanup)
    }

    fn cached_provider_is_current(
        &self,
        id: &str,
        summary: &ProviderSummary,
        manifest: &Manifest,
    ) -> bool {
        let Some(artifact) = manifest.providers.get(id) else {
            return false;
        };
        if !artifact_is_current(summary, artifact) {
            return false;
        }
        self.store.read_provider(id, manifest).is_ok()
    }

    /// Refreshes the index, then fetches changed provider shards concurrently.
    pub async fn refresh_all(&self) -> Result<BatchReport, AiError> {
        self.refresh_all_with(&self.network).await
    }

    /// Refreshes the catalog through `network`.
    pub async fn refresh_all_with(&self, network: &N) -> Result<BatchReport, AiError> {
        let index_refresh = self.refresh_index_with(network).await?;
        let ids: Vec<String> = {
            let _read = self.cache_access(CacheMode::Read)?;
            let (index, _) = self.store.read_index()?;
            index.providers.keys().cloned().collect()
        };
        let total = ids.len();
        let results: Vec<(String, Result<ProviderRefresh, AiError>)> =
            stream::iter(ids.into_iter().map(|id| async move {
                let result = self.refresh_provider_with(network, &id).await;
                (id, result)
            }))
            .buffer_unordered(REFRESH_CONCURRENCY)
            .collect()
            .await;
        let mut refreshed = 0;
        let mut unchanged = 0;
        let mut failed = Vec::new();
        for (provider_id, result) in results {
            match result {
                Ok(report) => match report.outcome {
                    RefreshOutcome::Refreshed => refreshed += 1,
                    RefreshOutcome::Unchanged | RefreshOutcome::Coalesced => unchanged += 1,
                },
                Err(error) => failed.push(ProviderFailure {
                    provider_id,
                    error: error.to_string(),
                }),
            }
        }
        failed.sort_by(|left, right| left.provider_id.cmp(&right.provider_id));
        Ok(BatchReport {
            index: index_refresh,
            total,
            refreshed,
            unchanged,
            failed,
        })
    }
}

fn response_too_large(limit: usize) -> AiError {
    AiError::InvalidData(format!("response exceeds the {limit} byte limit"))
}

fn append_chunk(bytes: &mut Vec<u8>, chunk: &[u8], limit: usize) -> Result<(), AiError> {
    if bytes.len().saturating_add(chunk.len()) > limit {
        return Err(response_too_large(limit));
    }
    bytes.extend_from_slice(chunk);
    Ok(())
}

fn verify_provider_size(id: &str, bytes: &[u8], expected: Option<u64>) -> Result<(), AiError> {
    let Some(expected) = expected else {
        return Ok(());
    };
    let received = bytes.len() as u64;
    if expected != received {
        return Err(AiError::InvalidData(format!(
            "provider '{id}' size {received} does not match index size {expected}"
        )));
    }
    Ok(())
}

fn verify_provider_hash(id: &str, bytes: &[u8], expected: Option<&str>) -> Result<(), AiError> {
    let Some(expected) = expected else {
        return Ok(());
    };
    let digest = sha256_hex(bytes);
    if !digest[..16].eq_ignore_ascii_case(expected) {
        return Err(AiError::InvalidData(format!(
            "provider '{id}' SHA-256 prefix does not match the index hash"
        )));
    }
    Ok(())
}

fn same_provider_summary(left: &ProviderSummary, right: &ProviderSummary) -> bool {
    left.id == right.id
        && left.hash == right.hash
        && left.bytes == right.bytes
        && left.model_count == right.model_count
}

fn ensure_cache_budget(manifest: &Manifest) -> Result<(), AiError> {
    let bytes = manifest.total_bytes();
    if bytes > MAX_CACHE_BYTES {
        return Err(AiError::CacheBudget {
            bytes,
            limit: MAX_CACHE_BYTES,
        });
    }
    Ok(())
}

fn publication_error(error: AiError, cleanup: Result<(), AiError>) -> AiError {
    match cleanup {
        Ok(()) => error,
        Err(cleanup) => AiError::Cache(format!("{error}; rollback cleanup failed: {cleanup}")),
    }
}

fn provider_refresh(
    id: &str,
    model_count: Option<u64>,
    outcome: RefreshOutcome,
) -> ProviderRefresh {
    ProviderRefresh {
        provider_id: id.to_owned(),
        outcome,
        model_count,
    }
}
