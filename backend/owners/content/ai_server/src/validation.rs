// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::error::AiError;
use crate::model::{Index, ProviderDocument};

pub const MAX_INDEX_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_PROVIDER_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_PROVIDERS: usize = 4096;
pub const MAX_MODELS_PER_PROVIDER: usize = 10_000;
pub const MAX_CACHE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_PROVIDER_ID_BYTES: usize = 128;
const MAX_MODEL_ID_BYTES: usize = 256;
const DIGEST_HEX_BYTES: usize = 64;
const SUPPORTED_INDEX_VERSION: u32 = 1;

/// Provider identifiers become cache file names and request paths, so only a
/// conservative ASCII identifier set is accepted.
pub fn is_valid_provider_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= MAX_PROVIDER_ID_BYTES
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes.iter().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'_' | b'-')
        })
}

pub(crate) fn validate_provider_id(value: &str) -> Result<(), AiError> {
    if is_valid_provider_id(value) {
        Ok(())
    } else {
        Err(AiError::InvalidProviderId(value.to_owned()))
    }
}

pub(crate) fn validate_digest(value: &str) -> Result<(), AiError> {
    if value.len() == DIGEST_HEX_BYTES
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        Ok(())
    } else {
        Err(AiError::Cache("invalid artifact digest".into()))
    }
}

pub(crate) fn parse_index(bytes: &[u8]) -> Result<Index, AiError> {
    if bytes.len() > MAX_INDEX_BYTES {
        return Err(AiError::InvalidData(format!(
            "index exceeds the {MAX_INDEX_BYTES} byte limit"
        )));
    }
    let index: Index = serde_json::from_slice(bytes)
        .map_err(|error| AiError::InvalidData(format!("index JSON: {error}")))?;
    validate_index(&index)?;
    Ok(index)
}

pub(crate) fn validate_index(index: &Index) -> Result<(), AiError> {
    if index.version != SUPPORTED_INDEX_VERSION {
        return Err(AiError::InvalidData(format!(
            "unsupported index version {}",
            index.version
        )));
    }
    if index.providers.len() > MAX_PROVIDERS {
        return Err(AiError::InvalidData(format!(
            "index lists more than {MAX_PROVIDERS} providers"
        )));
    }
    for (id, provider) in &index.providers {
        validate_provider_id(id)?;
        if provider.id != *id {
            return Err(AiError::InvalidData(format!(
                "provider key '{id}' does not match id '{}'",
                provider.id
            )));
        }
        if provider.name.trim().is_empty() {
            return Err(AiError::InvalidData(format!(
                "provider '{id}' has an empty name"
            )));
        }
        if provider.hash.as_deref().is_some_and(|hash| {
            hash.len() != 16 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit())
        }) {
            return Err(AiError::InvalidData(format!(
                "provider '{id}' has an invalid content hash"
            )));
        }
        if provider
            .bytes
            .is_some_and(|bytes| bytes > MAX_PROVIDER_BYTES as u64)
        {
            return Err(AiError::InvalidData(format!(
                "provider '{id}' declares a size above the {MAX_PROVIDER_BYTES} byte limit"
            )));
        }
        if provider
            .model_count
            .is_some_and(|count| count > MAX_MODELS_PER_PROVIDER as u64)
        {
            return Err(AiError::InvalidData(format!(
                "provider '{id}' declares too many models"
            )));
        }
    }
    Ok(())
}

pub(crate) fn parse_provider(bytes: &[u8], expected_id: &str) -> Result<ProviderDocument, AiError> {
    validate_provider_id(expected_id)?;
    if bytes.len() > MAX_PROVIDER_BYTES {
        return Err(AiError::InvalidData(format!(
            "provider shard exceeds the {MAX_PROVIDER_BYTES} byte limit"
        )));
    }
    let provider: ProviderDocument = serde_json::from_slice(bytes)
        .map_err(|error| AiError::InvalidData(format!("provider JSON: {error}")))?;
    validate_provider(&provider, expected_id)?;
    Ok(provider)
}

pub(crate) fn validate_provider(
    provider: &ProviderDocument,
    expected_id: &str,
) -> Result<(), AiError> {
    validate_provider_id(expected_id)?;
    if provider.id != expected_id {
        return Err(AiError::InvalidData(format!(
            "provider shard id '{}' does not match expected '{expected_id}'",
            provider.id
        )));
    }
    if provider.name.trim().is_empty() {
        return Err(AiError::InvalidData(format!(
            "provider '{}' has an empty name",
            provider.id
        )));
    }
    if provider.models.len() > MAX_MODELS_PER_PROVIDER {
        return Err(AiError::InvalidData(format!(
            "provider '{}' lists more than {MAX_MODELS_PER_PROVIDER} models",
            provider.id
        )));
    }
    for (id, model) in &provider.models {
        if model.id != *id {
            return Err(AiError::InvalidData(format!(
                "model key '{id}' does not match id '{}'",
                model.id
            )));
        }
        if id.is_empty() || id.len() > MAX_MODEL_ID_BYTES || id.contains('\0') {
            return Err(AiError::InvalidData(format!(
                "provider '{}' has an invalid model identifier",
                provider.id
            )));
        }
        if model.name.trim().is_empty() {
            return Err(AiError::InvalidData(format!(
                "model '{id}' has an empty name"
            )));
        }
        if model.model_type.as_str().trim().is_empty() {
            return Err(AiError::InvalidData(format!(
                "model '{id}' has an empty type"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../../../tests/backend/owners/content/ai_server/src/validation.rs"]
mod tests;
