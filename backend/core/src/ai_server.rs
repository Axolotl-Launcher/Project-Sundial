// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Desktop entry point for the runtime models.dev catalog cache.

use std::sync::Arc;

use axlauncher_ai_server::AiServer;
use axlauncher_network::ReqwestNetwork;

use super::data::DataRoot;

pub use axlauncher_ai_server::{
    AiError, ApiEndpoint, ApiKeyClass, ApiKeyInput, AuthConfig, BatchReport, Capabilities, Cost,
    CustomModel, CustomProvider, INDEX_URL, Index, IndexRefresh, IndexStatus, Limit,
    MODELS_DEV_ATTRIBUTION, Modalities, Model, ModelFilter, ModelRecord, ModelType, PROVIDERS_URL,
    ProviderAuthMode, ProviderDocument, ProviderFailure, ProviderRefresh, ProviderSelection,
    ProviderSummary, RefreshOutcome, SelectionError, ServerStatus, select_provider,
};

pub use axlauncher_ai_server::{ApiKeyClass as ProviderKeyClass, ApiKeyInput as ProviderKeyInput};

/// A desktop-bound AI catalog client. Cloning shares the cache and refresh state.
#[derive(Clone)]
pub struct DesktopAiServer {
    inner: Arc<AiServer<ReqwestNetwork>>,
}

impl DesktopAiServer {
    /// Binds the catalog cache to a desktop data root with the shared HTTP transport.
    pub fn bind(data: &DataRoot) -> Result<Self, AiError> {
        let network = ReqwestNetwork::desktop().map_err(AiError::from)?;
        Ok(Self {
            inner: Arc::new(AiServer::new(&data.0, network)),
        })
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

    pub async fn refresh_index(&self) -> Result<IndexRefresh, AiError> {
        self.inner.refresh_index().await
    }

    pub async fn refresh_provider(&self, id: &str) -> Result<ProviderRefresh, AiError> {
        self.inner.refresh_provider(id).await
    }

    pub async fn refresh_all(&self) -> Result<BatchReport, AiError> {
        self.inner.refresh_all().await
    }
}
