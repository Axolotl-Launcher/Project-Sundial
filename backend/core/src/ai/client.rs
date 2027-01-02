// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::sync::{Arc, Mutex, PoisonError};

use axlauncher_ai_client::{AiClient, ModelCatalog};
use axlauncher_ai_server::{AiError, ApiKeyInput, AuthConfig, Model, ProviderSelection};
use axlauncher_network::DnsResolution;
use axlauncher_network::auth::AuthHttp;

use super::ai_server::DesktopAiServer;

pub use axlauncher_ai_client::{
    AiClientError, AssistantMessage, ChatProtocol, ChatRequest, ChatResponse, ChatStream,
    DEFAULT_MAX_OUTPUT_TOKENS, FinishReason, Message, ResolvedTarget, StreamEvent, ToolCall,
    ToolChoice, ToolDefinition, Usage, resolve_target,
};

impl ModelCatalog for DesktopAiServer {
    fn select_provider(
        &self,
        key: &ApiKeyInput,
        requested: &str,
        config: &AuthConfig,
    ) -> Result<ProviderSelection, AiError> {
        DesktopAiServer::select_provider(self, key, requested, config)
    }

    fn model(&self, provider_id: &str, model_id: &str) -> Result<Model, AiError> {
        DesktopAiServer::model(self, provider_id, model_id)
    }
}

type TransportCache = Mutex<Option<(DnsResolution, Arc<AiClient<AuthHttp>>)>>;

#[derive(Clone, Default)]
pub struct DesktopAiClient {
    cache: Arc<TransportCache>,
}

impl DesktopAiClient {
    // no-trace: stateless facade constructor; no I/O or span context.
    pub fn new() -> Self {
        Self::default()
    }

    fn client(&self) -> Result<Arc<AiClient<AuthHttp>>, AiClientError> {
        self.client_for(crate::desktop::name_resolution::current())
    }

    fn client_for(&self, dns: DnsResolution) -> Result<Arc<AiClient<AuthHttp>>, AiClientError> {
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((cached, client)) = cache.as_ref()
            && *cached == dns
        {
            return Ok(Arc::clone(client));
        }
        let transport = AuthHttp::desktop(dns).map_err(AiClientError::from)?;
        let client = Arc::new(AiClient::new(transport));
        *cache = Some((dns, Arc::clone(&client)));
        Ok(client)
    }

    // no-trace: pure catalog resolution; no I/O or span context.
    pub fn resolve(
        &self,
        server: &DesktopAiServer,
        key: &ApiKeyInput,
        provider: &str,
        model: &str,
        protocol: Option<ChatProtocol>,
        config: &AuthConfig,
    ) -> Result<ResolvedTarget, AiClientError> {
        resolve_target(server, key, provider, model, protocol, config)
    }

    // no-trace: delegates to AiClient, which owns the request span.
    pub async fn chat(
        &self,
        target: &ResolvedTarget,
        key: &ApiKeyInput,
        request: &ChatRequest,
    ) -> Result<ChatResponse, AiClientError> {
        self.client()?.chat(target, key, request).await
    }

    // no-trace: delegates to AiClient, which owns the request span.
    pub async fn stream_chat(
        &self,
        target: &ResolvedTarget,
        key: &ApiKeyInput,
        request: &ChatRequest,
    ) -> Result<ChatStream, AiClientError> {
        self.client()?.stream_chat(target, key, request).await
    }
}

#[cfg(test)]
#[path = "../../../../tests/backend/core/src/ai/client.rs"]
mod tests;
