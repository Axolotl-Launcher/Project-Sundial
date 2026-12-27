// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::SelectionError;
use crate::model::{Index, ProviderSummary};
use crate::validation::is_valid_provider_id;

/// Caller-supplied API key input, including JSON null and absent values.
#[derive(Clone, Default, PartialEq, Eq)]
pub enum ApiKeyInput {
    #[default]
    Missing,
    Null,
    Text(String),
}

impl fmt::Debug for ApiKeyInput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => formatter.write_str("Missing"),
            Self::Null => formatter.write_str("Null"),
            Self::Text(_) => formatter.write_str("Text(<redacted>)"),
        }
    }
}

/// How an API key input is treated before selecting a provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiKeyClass {
    Anonymous,
    Placeholder,
    Custom,
}

impl ApiKeyInput {
    pub fn classify(&self) -> ApiKeyClass {
        let value = match self {
            Self::Missing | Self::Null => return ApiKeyClass::Anonymous,
            Self::Text(value) => value.trim(),
        };
        if value.is_empty() {
            return ApiKeyClass::Anonymous;
        }
        if ["public", "anonymous", "0000000000", "sk-whatever", "fake"]
            .iter()
            .any(|placeholder| value.eq_ignore_ascii_case(placeholder))
        {
            ApiKeyClass::Placeholder
        } else {
            ApiKeyClass::Custom
        }
    }

    /// Only a non-placeholder user value is treated as a real credential.
    pub fn is_credential(&self) -> bool {
        self.classify() == ApiKeyClass::Custom
    }
}

impl From<Option<&str>> for ApiKeyInput {
    fn from(value: Option<&str>) -> Self {
        value.map_or(Self::Missing, |text| Self::Text(text.to_owned()))
    }
}

impl From<Option<String>> for ApiKeyInput {
    fn from(value: Option<String>) -> Self {
        value.map_or(Self::Missing, Self::Text)
    }
}

impl From<Option<Option<String>>> for ApiKeyInput {
    fn from(value: Option<Option<String>>) -> Self {
        match value {
            None => Self::Missing,
            Some(None) => Self::Null,
            Some(Some(text)) => Self::Text(text),
        }
    }
}

impl From<&str> for ApiKeyInput {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}

impl From<String> for ApiKeyInput {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

/// A user-defined model entry or override.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomModel {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
}

/// A user-defined provider or an override for a catalog provider.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomProvider {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    /// Environment variable names required by this provider. `None` inherits
    /// the catalog provider's names when overriding one, or means no known
    /// credential requirement for a standalone custom provider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<Vec<String>>,
    #[serde(default)]
    pub anonymous: bool,
    #[serde(default)]
    pub models: Vec<CustomModel>,
}

impl CustomProvider {
    pub fn supports_anonymous_with(&self, catalog: Option<&ProviderSummary>) -> bool {
        if self.anonymous {
            return true;
        }
        match &self.env {
            Some(env) => env.is_empty(),
            None => catalog.is_none_or(|provider| provider.env.is_empty()),
        }
    }

    fn supports_anonymous_without_catalog(&self) -> bool {
        self.anonymous || self.env.as_ref().is_some_and(|env| env.is_empty())
    }
}

/// Explicit public/anonymous provider policy and user provider overrides.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthConfig {
    /// Ordered anonymous/public fallback provider identifiers.
    #[serde(default)]
    pub public_providers: Vec<String>,
    /// Custom providers and provider/model overrides; never persisted by the cache.
    #[serde(default)]
    pub custom_providers: Vec<CustomProvider>,
}

impl AuthConfig {
    fn custom(&self, id: &str) -> Option<&CustomProvider> {
        self.custom_providers
            .iter()
            .find(|provider| provider.id == id)
    }

    fn explicitly_public(&self, id: &str) -> bool {
        self.public_providers.iter().any(|public| public == id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderAuthMode {
    Anonymous,
    Credential,
}

/// The provider chosen for one request; it never carries the key value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderSelection {
    pub requested_provider: String,
    pub provider_id: String,
    pub provider_name: String,
    pub auth: ProviderAuthMode,
    pub fallback: bool,
    pub base_url: Option<String>,
    pub custom_models: Vec<CustomModel>,
}

/// Whether a provider may be called without a real credential.
pub fn provider_supports_anonymous(provider: &ProviderSummary, config: &AuthConfig) -> bool {
    supports_anonymous_summary(provider.id.as_str(), Some(provider), true, config)
}

/// Chooses a provider without sending or storing the supplied key.
pub fn select_provider(
    index: &Index,
    key: &ApiKeyInput,
    requested: &str,
    config: &AuthConfig,
) -> Result<ProviderSelection, SelectionError> {
    select_with_catalog(Some(index), key, requested, config)
}

pub(crate) fn select_provider_uncached(
    key: &ApiKeyInput,
    requested: &str,
    config: &AuthConfig,
) -> Result<ProviderSelection, SelectionError> {
    select_with_catalog(None, key, requested, config)
}

fn select_with_catalog(
    index: Option<&Index>,
    key: &ApiKeyInput,
    requested: &str,
    config: &AuthConfig,
) -> Result<ProviderSelection, SelectionError> {
    let requested = requested.trim();
    if !is_valid_provider_id(requested) {
        return Err(SelectionError::InvalidProviderId(requested.to_owned()));
    }
    let target = resolve_provider(index, requested, config)
        .ok_or_else(|| SelectionError::UnknownProvider(requested.to_owned()))?;

    if key.is_credential() {
        return Ok(target.selection(requested, ProviderAuthMode::Credential, false));
    }

    if supports_anonymous_indexed(index, requested, config) {
        return Ok(target.selection(requested, ProviderAuthMode::Anonymous, false));
    }

    let mut candidates = Vec::new();
    for id in &config.public_providers {
        push_candidate(&mut candidates, id.as_str());
    }
    if let Some(index) = index {
        let anonymous = index
            .providers
            .iter()
            .filter(|(_, provider)| provider.env.is_empty())
            .map(|(id, _)| id.as_str());
        for id in anonymous {
            push_candidate(&mut candidates, id);
        }
    }
    for provider in &config.custom_providers {
        push_candidate(&mut candidates, provider.id.as_str());
    }

    for candidate in candidates {
        if candidate == requested {
            continue;
        }
        let Some(target) = resolve_provider(index, candidate, config) else {
            continue;
        };
        if supports_anonymous_indexed(index, candidate, config) {
            return Ok(target.selection(requested, ProviderAuthMode::Anonymous, true));
        }
    }

    Err(SelectionError::NoAnonymousProvider(requested.to_owned()))
}

fn push_candidate<'a>(candidates: &mut Vec<&'a str>, candidate: &'a str) {
    if !candidates.contains(&candidate) {
        candidates.push(candidate);
    }
}

struct ResolvedProvider<'a> {
    id: &'a str,
    name: &'a str,
    base_url: Option<&'a str>,
    custom: Option<&'a CustomProvider>,
}

impl ResolvedProvider<'_> {
    fn selection(
        &self,
        requested: &str,
        auth: ProviderAuthMode,
        fallback: bool,
    ) -> ProviderSelection {
        ProviderSelection {
            requested_provider: requested.to_owned(),
            provider_id: self.id.to_owned(),
            provider_name: self.name.to_owned(),
            auth,
            fallback,
            base_url: self.base_url.map(str::to_owned),
            custom_models: self
                .custom
                .map(|custom| custom.models.clone())
                .unwrap_or_default(),
        }
    }
}

fn resolve_provider<'a>(
    index: Option<&'a Index>,
    id: &str,
    config: &'a AuthConfig,
) -> Option<ResolvedProvider<'a>> {
    let custom = config.custom(id);
    let summary = index.and_then(|index| index.providers.get(id));
    if custom.is_none() && summary.is_none() {
        return None;
    }
    if !is_valid_provider_id(id) {
        return None;
    }
    if let Some(custom) = custom {
        return Some(ResolvedProvider {
            id: custom.id.as_str(),
            name: custom.name.as_str(),
            base_url: custom.base_url.as_deref(),
            custom: Some(custom),
        });
    }
    let summary = summary?;
    Some(ResolvedProvider {
        id: summary.id.as_str(),
        name: summary.name.as_str(),
        base_url: None,
        custom: None,
    })
}

fn supports_anonymous_indexed(index: Option<&Index>, id: &str, config: &AuthConfig) -> bool {
    let summary = index.and_then(|index| index.providers.get(id));
    supports_anonymous_summary(id, summary, index.is_some(), config)
}

fn supports_anonymous_summary(
    id: &str,
    summary: Option<&ProviderSummary>,
    catalog_available: bool,
    config: &AuthConfig,
) -> bool {
    if config.explicitly_public(id) {
        return true;
    }
    if let Some(custom) = config.custom(id) {
        return if catalog_available {
            custom.supports_anonymous_with(summary)
        } else {
            custom.supports_anonymous_without_catalog()
        };
    }
    catalog_available && summary.is_some_and(|provider| provider.env.is_empty())
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/content/ai_server/src/policy.rs"]
mod tests;
