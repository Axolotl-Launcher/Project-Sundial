// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axlauncher_network_spi::Network;
use axlauncher_storage::{DataDir, FileLock};
use tokio::sync::Mutex as AsyncMutex;

use crate::error::AiError;
use crate::model::{Index, Model, ProviderDocument, ProviderSummary};
use crate::store::{CacheStore, Manifest, ProviderArtifact};
use crate::types::{IndexStatus, ModelFilter, ModelRecord, ServerStatus};
use crate::validation::validate_provider_id;
use crate::{INDEX_URL, MODELS_DEV_ATTRIBUTION};

#[path = "service/refresh.rs"]
mod refresh;
#[path = "service/selection.rs"]
mod selection;

const REFRESH_CONCURRENCY: usize = 8;

#[derive(Default)]
struct Generations {
    index: u64,
    providers: BTreeMap<String, u64>,
}

#[derive(Clone, Copy)]
enum CacheMode {
    Read,
    Write,
}

struct CacheAccess<'a> {
    _memory: MutexGuard<'a, ()>,
    _file: FileLock,
}

struct ProviderFlightCleanup<'a> {
    flights: &'a Mutex<BTreeMap<String, Arc<AsyncMutex<()>>>>,
    id: &'a str,
    flight: &'a Arc<AsyncMutex<()>>,
}

impl Drop for ProviderFlightCleanup<'_> {
    fn drop(&mut self) {
        retire_provider_flight(self.flights, self.id, self.flight);
    }
}

fn retire_provider_flight(
    flights: &Mutex<BTreeMap<String, Arc<AsyncMutex<()>>>>,
    id: &str,
    flight: &Arc<AsyncMutex<()>>,
) {
    let mut flights = flights.lock().unwrap_or_else(PoisonError::into_inner);
    if Arc::strong_count(flight) == 2
        && flights
            .get(id)
            .is_some_and(|current| Arc::ptr_eq(current, flight))
    {
        flights.remove(id);
    }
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
        let _read = match self.cache_access(CacheMode::Read) {
            Ok(access) => access,
            Err(error) => {
                status.cache_error = Some(error.to_string());
                return status;
            }
        };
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
        match self.store.provider_is_cached(id, manifest) {
            Ok(true) => {
                status.cached_providers += 1;
                status.stale_providers += usize::from(!artifact_is_current(summary, artifact));
                status.cached_models += artifact
                    .model_count
                    .and_then(|count| usize::try_from(count).ok())
                    .unwrap_or(0);
            }
            Ok(false) => {}
            Err(error) => record_cache_error(status, &error),
        }
    }

    fn cache_access(&self, mode: CacheMode) -> Result<CacheAccess<'_>, AiError> {
        let memory = self
            .cache_write
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let path = self.store.lock_path();
        let file = match mode {
            CacheMode::Read => FileLock::shared(&path),
            CacheMode::Write => FileLock::exclusive(&path),
        }
        .map_err(|error| AiError::Cache(format!("lock catalog cache: {error}")))?;
        Ok(CacheAccess {
            _memory: memory,
            _file: file,
        })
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
        let _read = self.cache_access(CacheMode::Read)?;
        let (mut index, manifest) = self.store.read_index()?;
        for (id, provider) in &mut index.providers {
            let cached = self
                .store
                .provider_is_cached(id, &manifest)
                .unwrap_or(false);
            provider.cached = cached;
            provider.stale = cached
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
        let _read = self.cache_access(CacheMode::Read)?;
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
        let _read = self.cache_access(CacheMode::Read)?;
        let (index, manifest) = self.store.read_index()?;
        let requested = filter
            .provider
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty());
        if let Some(id) = requested {
            return self.models_for_provider(id, &index, &manifest, filter);
        }
        Ok(self.collect_models(&index, &manifest, filter))
    }

    fn models_for_provider(
        &self,
        id: &str,
        index: &Index,
        manifest: &Manifest,
        filter: &ModelFilter,
    ) -> Result<Vec<ModelRecord>, AiError> {
        validate_provider_id(id)?;
        if !index.providers.contains_key(id) {
            return Err(AiError::UnknownProvider(id.to_owned()));
        }
        let provider = self.store.read_provider(id, manifest)?;
        Ok(provider_records(id, &provider, filter))
    }

    fn collect_models(
        &self,
        index: &Index,
        manifest: &Manifest,
        filter: &ModelFilter,
    ) -> Vec<ModelRecord> {
        index
            .providers
            .keys()
            .filter(|id| manifest.providers.contains_key(*id))
            .flat_map(|id| {
                self.store
                    .read_provider(id, manifest)
                    .map(|provider| provider_records(id, &provider, filter))
                    .unwrap_or_default()
            })
            .collect()
    }
}

fn record_cache_error(status: &mut ServerStatus, error: &AiError) {
    let message = error.to_string();
    match status.cache_error.as_mut() {
        Some(existing) => {
            existing.push_str("; ");
            existing.push_str(&message);
        }
        None => status.cache_error = Some(message),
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
    let hash_matches = match summary.hash.as_deref() {
        Some(hash) => artifact
            .upstream_hash
            .as_deref()
            .is_some_and(|upstream| upstream.eq_ignore_ascii_case(hash)),
        None => artifact.upstream_hash.is_none(),
    };
    hash_matches && summary.bytes.is_none_or(|bytes| bytes == artifact.bytes)
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/content/ai_server/src/service.rs"]
mod tests;
