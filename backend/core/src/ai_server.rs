// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Desktop entry point for the runtime models.dev catalog cache.

use std::sync::Arc;

use axlauncher_ai_server::AiServer;
use axlauncher_network::ReqwestNetwork;

use super::DesktopRuntime;
use super::composition::DesktopDrivers;
use super::data::DataRoot;
use super::downloads::DownloadOptions;
use super::events::DesktopEvents;

pub use axlauncher_ai_server::{
    AiError, ApiEndpoint, ApiKeyClass, ApiKeyInput, AuthConfig, BatchReport, Capabilities, Cost,
    CustomModel, CustomProvider, INDEX_URL, Index, IndexRefresh, IndexStatus, Limit,
    MAX_CACHE_BYTES, MODELS_DEV_ATTRIBUTION, Modalities, Model, ModelFilter, ModelRecord,
    ModelType, PROVIDERS_URL, ProviderAuthMode, ProviderDocument, ProviderFailure, ProviderRefresh,
    ProviderSelection, ProviderSummary, RefreshOutcome, SelectionError, ServerStatus,
    select_provider,
};

pub use axlauncher_ai_server::{ApiKeyClass as ProviderKeyClass, ApiKeyInput as ProviderKeyInput};

/// A desktop-bound AI catalog client. Cloning shares the cache and refresh state.
#[derive(Clone)]
pub struct DesktopAiServer {
    inner: Arc<AiServer<ReqwestNetwork>>,
    drivers: DesktopDrivers,
}

impl DesktopAiServer {
    /// Binds the catalog cache to a desktop data root and the current user's
    /// download-source/DNS preferences. Each refresh call applies the
    /// `DownloadOptions` it receives, so later settings changes reach the next
    /// request.
    // no-trace: constructs the catalog client and captures session drivers; refresh calls own their operations.
    pub fn bind(
        data: &DataRoot,
        options: &DownloadOptions,
        events: &DesktopEvents,
    ) -> Result<Self, AiError> {
        let drivers = events.session_drivers();
        let network = options.network(&drivers).map_err(AiError::Network)?;
        Ok(Self {
            inner: Arc::new(AiServer::new(&data.0, network)),
            drivers,
        })
    }

    fn current_network(&self, options: &DownloadOptions) -> Result<ReqwestNetwork, AiError> {
        options.network(&self.drivers).map_err(AiError::Network)
    }

    pub fn status(&self) -> ServerStatus {
        self.inner.status()
    }

    pub fn providers(&self) -> Result<Vec<ProviderSummary>, AiError> {
        self.inner.providers()
    }

    pub fn provider(&self, id: &str) -> Result<ProviderDocument, AiError> {
        self.inner.provider(id)
    }

    pub fn model(
        &self,
        provider_id: &str,
        model_id: &str,
    ) -> Result<axlauncher_ai_server::Model, AiError> {
        self.inner.model(provider_id, model_id)
    }

    pub fn models(&self, filter: &ModelFilter) -> Result<Vec<ModelRecord>, AiError> {
        self.inner.models(filter)
    }

    pub fn select_provider(
        &self,
        key: &ApiKeyInput,
        requested: &str,
        config: &AuthConfig,
    ) -> Result<ProviderSelection, AiError> {
        self.inner.select_provider(key, requested, config)
    }

    // no-trace: delegates to the inner AiServer refresh; the catalog operation owns its span.
    pub fn refresh_index(
        &self,
        runtime: &DesktopRuntime,
        options: &DownloadOptions,
    ) -> Result<IndexRefresh, AiError> {
        let network = self.current_network(options)?;
        runtime
            .wait_local_background(self.inner.refresh_index_with(&network))
            .map_err(|error| AiError::Network(error.to_string()))?
    }

    // no-trace: delegates to the inner AiServer refresh; the catalog operation owns its span.
    pub fn refresh_provider(
        &self,
        runtime: &DesktopRuntime,
        options: &DownloadOptions,
        id: &str,
    ) -> Result<ProviderRefresh, AiError> {
        let network = self.current_network(options)?;
        runtime
            .wait_local_background(self.inner.refresh_provider_with(&network, id))
            .map_err(|error| AiError::Network(error.to_string()))?
    }

    // no-trace: delegates to the inner AiServer refresh; the catalog operation owns its span.
    pub fn refresh_all(
        &self,
        runtime: &DesktopRuntime,
        options: &DownloadOptions,
    ) -> Result<BatchReport, AiError> {
        let network = self.current_network(options)?;
        runtime
            .wait_local_background(self.inner.refresh_all_with(&network))
            .map_err(|error| AiError::Network(error.to_string()))?
    }
}
