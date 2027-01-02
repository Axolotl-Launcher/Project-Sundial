// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_ai_server::{
    AiError, AiServer, ApiKeyInput, AuthConfig, Model, ModelType, ProviderAuthMode,
    ProviderSelection,
};
use axlauncher_network_spi::Network;
use url::Url;

use crate::{AiClientError, ChatProtocol};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedTarget {
    pub requested_provider: String,
    pub provider_id: String,
    pub provider_name: String,
    pub model_id: String,
    pub model_name: String,
    pub protocol: ChatProtocol,
    pub url: String,
    pub auth: ProviderAuthMode,
    pub fallback: bool,
    pub allow_http: bool,
    pub supports_tools: bool,
    pub supports_temperature: bool,
    pub supports_top_p: bool,
    pub supports_top_k: bool,
    pub output_limit: Option<u64>,
    pub request_limit: Option<u64>,
}

pub trait ModelCatalog {
    fn select_provider(
        &self,
        key: &ApiKeyInput,
        requested: &str,
        config: &AuthConfig,
    ) -> Result<ProviderSelection, AiError>;

    fn model(&self, provider_id: &str, model_id: &str) -> Result<Model, AiError>;
}

impl<N: Network + Sync> ModelCatalog for AiServer<N> {
    fn select_provider(
        &self,
        key: &ApiKeyInput,
        requested: &str,
        config: &AuthConfig,
    ) -> Result<ProviderSelection, AiError> {
        AiServer::select_provider(self, key, requested, config)
    }

    fn model(&self, provider_id: &str, model_id: &str) -> Result<Model, AiError> {
        AiServer::model(self, provider_id, model_id)
    }
}

// no-trace: pure in-memory AI encoding, decoding, parsing or dispatch; no I/O or span context.
pub fn resolve_target<C: ModelCatalog + ?Sized>(
    catalog: &C,
    key: &ApiKeyInput,
    requested_provider: &str,
    model_id: &str,
    protocol: Option<ChatProtocol>,
    config: &AuthConfig,
) -> Result<ResolvedTarget, AiClientError> {
    let model_id = model_id.trim();
    if model_id.is_empty() {
        return Err(AiClientError::InvalidRequest(
            "model id is required".to_owned(),
        ));
    }
    let selection = catalog.select_provider(key, requested_provider, config)?;
    let custom = selection
        .custom_models
        .iter()
        .find(|model| model.id == model_id)
        .cloned();
    let catalog_model = catalog.model(&selection.provider_id, model_id);
    match (catalog_model, custom) {
        (Ok(model), custom) => {
            resolve_catalog_model(selection, model, custom.as_ref(), model_id, protocol)
        }
        (Err(_), Some(custom)) => resolve_custom_model(
            selection,
            custom.id.as_str(),
            custom.name.as_deref(),
            custom.base_url.as_deref(),
            protocol,
        ),
        (Err(_), None) if selection.base_url.is_some() => {
            resolve_custom_model(selection, model_id, None, None, protocol)
        }
        (Err(error), None) => Err(error.into()),
    }
}

fn resolve_catalog_model(
    selection: ProviderSelection,
    model: Model,
    custom: Option<&axlauncher_ai_server::CustomModel>,
    model_id: &str,
    protocol: Option<ChatProtocol>,
) -> Result<ResolvedTarget, AiClientError> {
    if model.model_type != ModelType::Chat {
        return Err(AiClientError::NotChatModel {
            provider: selection.provider_id,
            model: model.id,
        });
    }
    let custom_base_url = custom.and_then(|model| model.base_url.clone());
    let provider_base_url = selection.base_url.clone();
    let user_base_url = custom_base_url.as_deref().or(provider_base_url.as_deref());
    let chosen = choose_protocol(&selection, &model, protocol, user_base_url.is_some())?;
    let endpoint = model.api.get(chosen.as_str());
    let base_url = user_base_url
        .or_else(|| endpoint.map(|endpoint| endpoint.base_url.as_str()))
        .ok_or(AiClientError::InvalidEndpoint(
            "model endpoint has no base URL",
        ))?;
    let path = endpoint
        .and_then(|endpoint| endpoint.path.as_deref())
        .unwrap_or(chosen.default_path());
    let allow_http = user_base_url.is_some();
    let url = compose_url(base_url, path, allow_http)?;
    Ok(ResolvedTarget {
        requested_provider: selection.requested_provider,
        provider_id: selection.provider_id,
        provider_name: selection.provider_name,
        model_id: model_id.to_owned(),
        model_name: model.name.clone(),
        protocol: chosen,
        url,
        auth: selection.auth,
        fallback: selection.fallback,
        allow_http,
        supports_tools: model.capabilities.tools,
        supports_temperature: model.capabilities.temperature,
        supports_top_p: model.capabilities.top_p,
        supports_top_k: model.capabilities.top_k,
        output_limit: model.limit.output,
        request_limit: model.limit.request_bytes,
    })
}

fn resolve_custom_model(
    selection: ProviderSelection,
    model_id: &str,
    model_name: Option<&str>,
    model_base_url: Option<&str>,
    protocol: Option<ChatProtocol>,
) -> Result<ResolvedTarget, AiClientError> {
    let chosen = protocol.unwrap_or(ChatProtocol::ChatCompletions);
    let base_url =
        model_base_url
            .or(selection.base_url.as_deref())
            .ok_or(AiClientError::InvalidEndpoint(
                "custom model requires a base URL",
            ))?;
    let url = compose_url(base_url, chosen.default_path(), true)?;
    let model_name = model_name.unwrap_or(model_id).to_owned();
    Ok(ResolvedTarget {
        requested_provider: selection.requested_provider,
        provider_id: selection.provider_id,
        provider_name: selection.provider_name,
        model_id: model_id.to_owned(),
        model_name,
        protocol: chosen,
        url,
        auth: selection.auth,
        fallback: selection.fallback,
        allow_http: true,
        supports_tools: true,
        supports_temperature: true,
        supports_top_p: true,
        supports_top_k: true,
        output_limit: None,
        request_limit: None,
    })
}

fn choose_protocol(
    selection: &ProviderSelection,
    model: &Model,
    requested: Option<ChatProtocol>,
    has_base_override: bool,
) -> Result<ChatProtocol, AiClientError> {
    let supported =
        |protocol: ChatProtocol| model.api.contains_key(protocol.as_str()) || has_base_override;
    if let Some(protocol) = requested {
        if supported(protocol) {
            return Ok(protocol);
        }
        return Err(AiClientError::UnsupportedProtocol {
            provider: selection.provider_id.clone(),
            model: model.id.clone(),
            protocol: protocol.as_str().to_owned(),
        });
    }
    if let Some(protocol) = model
        .recommended_api
        .as_deref()
        .and_then(ChatProtocol::parse)
        && supported(protocol)
    {
        return Ok(protocol);
    }
    if let Some(protocol) = ChatProtocol::ALL
        .into_iter()
        .find(|protocol| model.api.contains_key(protocol.as_str()))
    {
        return Ok(protocol);
    }
    if has_base_override {
        return Ok(ChatProtocol::ChatCompletions);
    }
    Err(AiClientError::UnsupportedProtocol {
        provider: selection.provider_id.clone(),
        model: model.id.clone(),
        protocol: "chat".to_owned(),
    })
}

fn compose_url(base_url: &str, path: &str, allow_http: bool) -> Result<String, AiClientError> {
    let base = Url::parse(base_url.trim())
        .map_err(|_| AiClientError::InvalidEndpoint("base URL is not a valid URL"))?;
    let scheme = base.scheme();
    if scheme != "https" && !(allow_http && scheme == "http") {
        return Err(AiClientError::InvalidEndpoint(
            "base URL must use HTTPS unless it is a custom provider or model",
        ));
    }
    if !base.username().is_empty() || base.password().is_some() {
        return Err(AiClientError::InvalidEndpoint(
            "base URL must not include credentials",
        ));
    }
    if base.query().is_some() || base.fragment().is_some() {
        return Err(AiClientError::InvalidEndpoint(
            "base URL must not include a query or fragment",
        ));
    }
    let path = path.trim();
    if path.is_empty()
        || path.starts_with("http://")
        || path.starts_with("https://")
        || path.contains('?')
        || path.contains('#')
        || path.chars().any(char::is_whitespace)
    {
        return Err(AiClientError::InvalidEndpoint(
            "endpoint path must be a relative path",
        ));
    }
    let normalized = if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("/{path}")
    };
    let joined = format!("{}{normalized}", base_url.trim().trim_end_matches('/'));
    let parsed = Url::parse(&joined)
        .map_err(|_| AiClientError::InvalidEndpoint("endpoint URL is invalid"))?;
    if parsed.scheme() != scheme || parsed.host_str() != base.host_str() {
        return Err(AiClientError::InvalidEndpoint(
            "endpoint path changed the URL origin",
        ));
    }
    if !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(AiClientError::InvalidEndpoint(
            "endpoint URL contains unsupported components",
        ));
    }
    Ok(parsed.to_string())
}
