// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axlauncher_network_spi::Network;
use axlauncher_storage::DataDir;
use tokio::sync::Mutex as AsyncMutex;

use crate::error::AiError;
use crate::model::{Index, Model, ProviderDocument, ProviderSummary};
use crate::policy::{
    ApiKeyInput, AuthConfig, ProviderSelection, select_provider as select_from_policy,
};
use crate::store::{CacheStore, Manifest, ProviderArtifact};
use crate::validation::validate_provider_id;
use crate::{INDEX_URL, MODELS_DEV_ATTRIBUTION};

use crate::types::{IndexStatus, ModelFilter, ModelRecord, ServerStatus};

#[path = "service/refresh.rs"]
mod refresh;

const REFRESH_CONCURRENCY: usize = 8;

#[derive(Default)]
struct Generations {
    index: u64,
    providers: BTreeMap<String, u64>,
}

/// Runtime catalog cache backed by models.dev v2 and an injected network.
pub struct AiServer<N> {
    store: CacheStore,
    network: N,
    cache_write: Mutex<()>,
    index_flight: AsyncMutex<()>,
    provider_flights: Mutex<BTreeMap<String, Arc<AsyncMutex<()>>>>,
    generations: Mutex<Generations>,
}

impl<N> AiServer<N> {
    pub fn new(data: &DataDir, network: N) -> Self {
        Self {
            store: CacheStore::new(data),
            network,
            cache_write: Mutex::new(()),
            index_flight: AsyncMutex::new(()),
            provider_flights: Mutex::new(BTreeMap::new()),
            generations: Mutex::new(Generations::default()),
        }
    }

    /// Current cache state. Missing cache data is reported without failing.
    pub fn status(&self) -> ServerStatus {
        let mut status = self.empty_status();
        let manifest = match self.store.read_manifest() {
            Ok(manifest) => manifest,
            Err(error) => {
                status.cache_error = Some(error.to_string());
                return status;
            }
        };
        self.fill_status(&mut status, &manifest);
        status
    }

    fn empty_status(&self) -> ServerStatus {
        ServerStatus {
            source: INDEX_URL.to_owned(),
            attribution: MODELS_DEV_ATTRIBUTION.to_owned(),
            cache_dir: self.store.root().to_path_buf(),
            index: None,
            cached_providers: 0,
            stale_providers: 0,
            cached_models: 0,
            total_providers: 0,
            total_models: 0,
            cache_error: None,
        }
    }

    fn fill_status(&self, status: &mut ServerStatus, manifest: &Manifest) {
        if manifest.index.is_none() {
            return;
        }
        let index = match self.store.read_index_with(manifest) {
            Ok(index) => index,
            Err(AiError::IndexUnavailable) => return,
            Err(error) => {
                status.cache_error = Some(error.to_string());
                return;
            }
        };
        let models = total_models(&index);
        status.total_providers = index.providers.len();
        status.total_models = models;
        if let Some(artifact) = manifest.index.as_ref() {
            status.index = Some(IndexStatus {
                version: index.version,
                fetched_at: artifact.fetched_at,
                sha256: artifact.sha256.clone(),
                bytes: artifact.bytes,
                providers: index.providers.len(),
                models,
            });
        }
        self.fill_provider_counts(status, &index, manifest);
    }

    fn fill_provider_counts(&self, status: &mut ServerStatus, index: &Index, manifest: &Manifest) {
        for (id, summary) in &index.providers {
            self.count_provider(status, id, summary, manifest);
        }
    }

    fn count_provider(
        &self,
        status: &mut ServerStatus,
        id: &str,
        summary: &ProviderSummary,
        manifest: &Manifest,
    ) {
        let Some(artifact) = manifest.providers.get(id) else {
            return;
        };
        if !self.store.provider_file_present(id, manifest) {
            return;
        }
        status.cached_providers += 1;
        status.stale_providers += usize::from(!artifact_is_current(summary, artifact));
        status.cached_models += summary
            .model_count
            .and_then(|count| usize::try_from(count).ok())
            .unwrap_or(0);
    }

    fn cache_write_guard(&self) -> MutexGuard<'_, ()> {
        self.cache_write
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn index_generation(&self) -> u64 {
        self.generations
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .index
    }

    fn bump_index_generation(&self) -> u64 {
        let mut generations = self
            .generations
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        generations.index += 1;
        generations.index
    }

    fn provider_generation(&self, id: &str) -> u64 {
        self.generations
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .providers
            .get(id)
            .copied()
            .unwrap_or(0)
    }

    fn bump_provider_generation(&self, id: &str) -> u64 {
        let mut generations = self
            .generations
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let generation = generations.providers.entry(id.to_owned()).or_default();
        *generation += 1;
        *generation
    }

    fn provider_flight(&self, id: &str) -> Arc<AsyncMutex<()>> {
        let mut flights = self
            .provider_flights
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        Arc::clone(
            flights
                .entry(id.to_owned())
                .or_insert_with(|| Arc::new(AsyncMutex::new(()))),
        )
    }
}

impl<N: Network + Sync> AiServer<N> {
    /// Lists index providers, marking those with a valid cached shard.
    pub fn providers(&self) -> Result<Vec<ProviderSummary>, AiError> {
        let (mut index, manifest) = self.store.read_index()?;
        for (id, provider) in &mut index.providers {
            provider.cached = manifest.providers.contains_key(id)
                && self.store.provider_file_present(id, &manifest);
            provider.stale = provider.cached
                && manifest
                    .providers
                    .get(id)
                    .is_some_and(|artifact| !artifact_is_current(provider, artifact));
        }
        Ok(index.providers.into_values().collect())
    }

    pub fn provider(&self, id: &str) -> Result<ProviderDocument, AiError> {
        let id = id.trim();
        validate_provider_id(id)?;
        let (index, manifest) = self.store.read_index()?;
        if !index.providers.contains_key(id) {
            return Err(AiError::UnknownProvider(id.to_owned()));
        }
        self.store.read_provider(id, &manifest)
    }

    pub fn model(&self, provider_id: &str, model_id: &str) -> Result<Model, AiError> {
        let provider = self.provider(provider_id)?;
        provider
            .models
            .get(model_id)
            .cloned()
            .ok_or_else(|| AiError::UnknownModel {
                provider: provider_id.trim().to_owned(),
                model: model_id.to_owned(),
            })
    }

    pub fn models(&self, filter: &ModelFilter) -> Result<Vec<ModelRecord>, AiError> {
        let (index, manifest) = self.store.read_index()?;
        let ids = self.model_provider_ids(filter, &index, &manifest)?;
        self.collect_models(&ids, filter, &manifest)
    }

    fn model_provider_ids(
        &self,
        filter: &ModelFilter,
        index: &Index,
        manifest: &Manifest,
    ) -> Result<Vec<String>, AiError> {
        let requested = filter
            .provider
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty());
        let Some(id) = requested else {
            return Ok(manifest
                .providers
                .keys()
                .filter(|id| index.providers.contains_key(*id))
                .cloned()
                .collect());
        };
        validate_provider_id(id)?;
        if !index.providers.contains_key(id) {
            return Err(AiError::UnknownProvider(id.to_owned()));
        }
        if !self.store.provider_file_present(id, manifest) {
            return Err(AiError::ProviderNotCached(id.to_owned()));
        }
        Ok(vec![id.to_owned()])
    }

    fn collect_models(
        &self,
        ids: &[String],
        filter: &ModelFilter,
        manifest: &Manifest,
    ) -> Result<Vec<ModelRecord>, AiError> {
        let mut records = Vec::new();
        for id in ids {
            let provider = self.store.read_provider(id, manifest)?;
            records.extend(provider_records(id, &provider, filter));
        }
        Ok(records)
    }

    /// Resolves an API key input and provider fallback using the cached index.
    pub fn select_provider(
        &self,
        key: &ApiKeyInput,
        requested: &str,
        config: &AuthConfig,
    ) -> Result<ProviderSelection, AiError> {
        let (index, _) = self.store.read_index()?;
        Ok(select_from_policy(&index, key, requested, config)?)
    }
}

fn provider_records(
    id: &str,
    provider: &ProviderDocument,
    filter: &ModelFilter,
) -> Vec<ModelRecord> {
    provider
        .models
        .values()
        .filter(|model| filter.matches(id, &provider.name, model))
        .map(|model| ModelRecord {
            provider_id: id.to_owned(),
            provider_name: provider.name.clone(),
            model: model.clone(),
        })
        .collect()
}

fn total_models(index: &Index) -> usize {
    index
        .providers
        .values()
        .filter_map(|provider| provider.model_count)
        .filter_map(|count| usize::try_from(count).ok())
        .sum()
}

fn artifact_is_current(summary: &ProviderSummary, artifact: &ProviderArtifact) -> bool {
    summary.hash.is_some()
        && summary.hash == artifact.upstream_hash
        && summary.bytes.is_none_or(|bytes| bytes == artifact.bytes)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/content/ai_server/src/service.rs"]
mod tests;
