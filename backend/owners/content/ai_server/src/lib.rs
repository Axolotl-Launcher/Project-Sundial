// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

#![forbid(unsafe_code)]

mod cost;
mod error;
mod model;
pub mod policy;
mod service;
mod store;
mod types;
mod validation;

pub use cost::Cost;
pub use error::{AiError, SelectionError};
pub use model::{
    ApiEndpoint, Capabilities, Index, Limit, Modalities, Model, ModelType, ProviderDocument,
    ProviderSummary,
};
pub use policy::{
    ApiKeyClass, ApiKeyInput, AuthConfig, CustomModel, CustomProvider, ProviderAuthMode,
    ProviderSelection, select_provider,
};
pub use service::AiServer;
pub use types::{
    BatchReport, IndexRefresh, IndexStatus, ModelFilter, ModelRecord, ProviderFailure,
    ProviderRefresh, RefreshOutcome, ServerStatus,
};
pub use validation::{
    MAX_CACHE_BYTES, MAX_INDEX_BYTES, MAX_MODELS_PER_PROVIDER, MAX_PROVIDER_BYTES, MAX_PROVIDERS,
    is_valid_provider_id,
};

pub const INDEX_URL: &str = "https://models.dev/experimental/v2.0/index.json";
pub const PROVIDERS_URL: &str = "https://models.dev/experimental/v2.0/providers/";
pub const MODELS_DEV_ATTRIBUTION: &str = "models.dev (https://models.dev), MIT License";
