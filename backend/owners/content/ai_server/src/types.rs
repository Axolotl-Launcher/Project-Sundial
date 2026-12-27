// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::path::PathBuf;

use crate::model::{Model, ModelType};

/// Result of one catalog refresh attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshOutcome {
    Refreshed,
    Unchanged,
    Coalesced,
}

impl RefreshOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Refreshed => "refreshed",
            Self::Unchanged => "unchanged",
            Self::Coalesced => "coalesced",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexRefresh {
    pub outcome: RefreshOutcome,
    pub version: Option<u32>,
    pub providers: usize,
    pub models: usize,
    pub fetched_at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderRefresh {
    pub provider_id: String,
    pub outcome: RefreshOutcome,
    pub model_count: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderFailure {
    pub provider_id: String,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchReport {
    pub index: IndexRefresh,
    pub total: usize,
    pub refreshed: usize,
    pub unchanged: usize,
    pub failed: Vec<ProviderFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexStatus {
    pub version: u32,
    pub fetched_at: u64,
    pub sha256: String,
    pub bytes: u64,
    pub providers: usize,
    pub models: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerStatus {
    pub source: String,
    pub attribution: String,
    pub cache_dir: PathBuf,
    pub index: Option<IndexStatus>,
    pub cached_providers: usize,
    pub stale_providers: usize,
    pub cached_models: usize,
    pub total_providers: usize,
    pub total_models: usize,
    pub cache_error: Option<String>,
}

/// Search and capability filters over cached model metadata.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModelFilter {
    pub provider: Option<String>,
    pub query: Option<String>,
    pub model_type: Option<ModelType>,
    pub input_modality: Option<String>,
    pub output_modality: Option<String>,
    pub require_tools: bool,
    pub require_reasoning: bool,
    pub require_structured_output: bool,
    pub min_context: Option<u64>,
    pub min_output: Option<u64>,
    pub max_input_price: Option<f64>,
    pub max_output_price: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelRecord {
    pub provider_id: String,
    pub provider_name: String,
    pub model: Model,
}

impl ModelFilter {
    pub(crate) fn matches(&self, provider_id: &str, provider_name: &str, model: &Model) -> bool {
        self.matches_type(model)
            && self.matches_modalities(model)
            && self.matches_capabilities(model)
            && self.matches_limits(model)
            && self.matches_prices(model)
            && self.matches_query(provider_id, provider_name, model)
    }

    fn matches_type(&self, model: &Model) -> bool {
        self.model_type
            .as_ref()
            .is_none_or(|kind| kind == &model.model_type)
    }

    fn matches_modalities(&self, model: &Model) -> bool {
        !self.input_modality.as_deref().is_some_and(|modality| {
            !model
                .modalities
                .input
                .iter()
                .any(|value| value.eq_ignore_ascii_case(modality))
        }) && !self.output_modality.as_deref().is_some_and(|modality| {
            !model
                .modalities
                .output
                .iter()
                .any(|value| value.eq_ignore_ascii_case(modality))
        })
    }

    fn matches_capabilities(&self, model: &Model) -> bool {
        (!self.require_tools || model.capabilities.tools)
            && (!self.require_reasoning || model.capabilities.reasoning)
            && (!self.require_structured_output || model.capabilities.structured_output)
    }

    fn matches_limits(&self, model: &Model) -> bool {
        !self
            .min_context
            .is_some_and(|minimum| model.limit.context.is_none_or(|value| value < minimum))
            && !self
                .min_output
                .is_some_and(|minimum| model.limit.output.is_none_or(|value| value < minimum))
    }

    fn matches_prices(&self, model: &Model) -> bool {
        !self
            .max_input_price
            .is_some_and(|maximum| model.cost.input.is_none_or(|price| price > maximum))
            && !self
                .max_output_price
                .is_some_and(|maximum| model.cost.output.is_none_or(|price| price > maximum))
    }

    fn matches_query(&self, provider_id: &str, provider_name: &str, model: &Model) -> bool {
        let Some(query) = self
            .query
            .as_deref()
            .map(str::trim)
            .filter(|query| !query.is_empty())
        else {
            return true;
        };
        let needle = query.to_lowercase();
        let haystack = [
            provider_id,
            provider_name,
            model.id.as_str(),
            model.name.as_str(),
            model.family.as_deref().unwrap_or(""),
            model.description.as_deref().unwrap_or(""),
        ];
        haystack
            .iter()
            .any(|value| value.to_lowercase().contains(&needle))
    }
}
