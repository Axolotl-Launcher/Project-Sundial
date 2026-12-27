// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_network_spi::FetchError;
use thiserror::Error;

/// Failure while reading, syncing, or querying the models.dev catalog.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum AiError {
    #[error("the models.dev catalog index is not cached yet")]
    IndexUnavailable,
    #[error("provider '{0}' is not present in the models.dev index")]
    UnknownProvider(String),
    #[error("model '{model}' is not present for provider '{provider}'")]
    UnknownModel { provider: String, model: String },
    #[error("provider '{0}' is not cached; refresh it first")]
    ProviderNotCached(String),
    #[error("invalid provider identifier: '{0}'")]
    InvalidProviderId(String),
    #[error("invalid models.dev data: {0}")]
    InvalidData(String),
    #[error("models.dev request failed: {0}")]
    Network(String),
    #[error("catalog cache error: {0}")]
    Cache(String),
    #[error(transparent)]
    Selection(#[from] SelectionError),
}

impl From<FetchError> for AiError {
    fn from(error: FetchError) -> Self {
        Self::Network(error.to_string())
    }
}

/// Failure while resolving a provider for an API key input.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SelectionError {
    #[error("provider '{0}' is not present in the catalog or custom providers")]
    UnknownProvider(String),
    #[error("provider '{0}' requires a credential and no anonymous fallback is available")]
    NoAnonymousProvider(String),
}
