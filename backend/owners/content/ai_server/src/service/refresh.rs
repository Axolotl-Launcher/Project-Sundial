// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_network_spi::{FetchKind, Network};
use futures::stream::{self, StreamExt};

use super::{AiServer, REFRESH_CONCURRENCY, artifact_is_current, total_models};
use crate::error::AiError;
use crate::model::ProviderSummary;
use crate::store::{Artifact, Manifest, ProviderArtifact, now_unix_seconds, sha256_hex};
use crate::types::{BatchReport, IndexRefresh, ProviderFailure, ProviderRefresh, RefreshOutcome};
use crate::validation::{
    MAX_INDEX_BYTES, MAX_PROVIDER_BYTES, parse_index, parse_provider, validate_provider_id,
};
use crate::{INDEX_URL, PROVIDERS_URL};

impl<N: Network + Sync> AiServer<N> {
    /// Fetches and validates the models.dev index. Concurrent calls coalesce.
    pub async fn refresh_index(&self) -> Result<IndexRefresh, AiError> {
        let before = self.index_generation();
        let _flight = self.index_flight.lock().await;
        if self.index_generation() != before {
            return Ok(self.coalesced_index_refresh());
        }

        let bytes = self.fetch_bytes(INDEX_URL).await?;
        if bytes.len() > MAX_INDEX_BYTES {
            return Err(AiError::InvalidData(format!(
                "index exceeds the {MAX_INDEX_BYTES} byte limit"
            )));
        }
        let index = parse_index(&bytes)?;
        let fetched_at = now_unix_seconds();
        let sha256 = sha256_hex(&bytes);
        let version = index.version;
        let providers = index.providers.len();
        let models = total_models(&index);
        let bytes_len = bytes.len() as u64;

        {
            let _write = self.cache_write_guard();
            let mut manifest = self.store.manifest_for_update();
            manifest.source = INDEX_URL.to_owned();
            manifest
                .providers
                .retain(|id, _| index.providers.contains_key(id));
            manifest.index = Some(Artifact {
                fetched_at,
                sha256,
                bytes: bytes_len,
                version: Some(version),
                upstream_hash: None,
            });
            self.store.write_index(&bytes)?;
            self.store.write_manifest(&manifest)?;
        }
        self.bump_index_generation();
        Ok(IndexRefresh {
            outcome: RefreshOutcome::Refreshed,
            version: Some(version),
            providers,
            models,
            fetched_at: Some(fetched_at),
        })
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
        let id = id.trim();
        validate_provider_id(id)?;
        let before = self.provider_generation(id);
        let flight = self.provider_flight(id);
        let _flight = flight.lock().await;
        if self.provider_generation(id) != before {
            return Ok(provider_refresh(id, None, RefreshOutcome::Coalesced));
        }

        let (index, manifest) = self.store.read_index()?;
        let summary = index
            .providers
            .get(id)
            .ok_or_else(|| AiError::UnknownProvider(id.to_owned()))?
            .clone();
        if self.cached_provider_is_current(id, &summary, &manifest) {
            return Ok(provider_refresh(
                id,
                summary.model_count,
                RefreshOutcome::Unchanged,
            ));
        }

        let bytes = self.fetch_provider_bytes(id, &summary).await?;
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
        id: &str,
        summary: &ProviderSummary,
    ) -> Result<Vec<u8>, AiError> {
        let url = format!("{PROVIDERS_URL}{id}.json");
        let bytes = self.fetch_bytes(&url).await?;
        if bytes.len() > MAX_PROVIDER_BYTES {
            return Err(AiError::InvalidData(format!(
                "provider '{id}' exceeds the {MAX_PROVIDER_BYTES} byte limit"
            )));
        }
        let Some(expected) = summary.bytes else {
            return Ok(bytes);
        };
        let received = bytes.len() as u64;
        if expected != received {
            return Err(AiError::InvalidData(format!(
                "provider '{id}' size {received} does not match index size {expected}"
            )));
        }
        Ok(bytes)
    }

    async fn fetch_bytes(&self, url: &str) -> Result<Vec<u8>, AiError> {
        self.network
            .fetch_with(url, FetchKind::Metadata, |result| result)
            .await
            .map_err(AiError::from)
    }

    fn commit_provider(
        &self,
        id: &str,
        summary: &ProviderSummary,
        bytes: &[u8],
        model_count: usize,
    ) -> Result<(), AiError> {
        let _write = self.cache_write_guard();
        let mut manifest = self.store.manifest_for_update();
        if manifest.index.is_none() {
            return Err(AiError::IndexUnavailable);
        }
        let artifact = ProviderArtifact {
            fetched_at: now_unix_seconds(),
            sha256: sha256_hex(bytes),
            bytes: bytes.len() as u64,
            upstream_hash: summary.hash.clone(),
            model_count: Some(model_count as u64),
        };
        self.store.write_provider(id, bytes)?;
        manifest.providers.insert(id.to_owned(), artifact);
        self.store.write_manifest(&manifest)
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
        let index_refresh = self.refresh_index().await?;
        let (index, _) = self.store.read_index()?;
        let ids: Vec<String> = index.providers.keys().cloned().collect();
        let total = ids.len();
        let results: Vec<(String, Result<ProviderRefresh, AiError>)> =
            stream::iter(ids.into_iter().map(|id| async move {
                let result = self.refresh_provider(&id).await;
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
