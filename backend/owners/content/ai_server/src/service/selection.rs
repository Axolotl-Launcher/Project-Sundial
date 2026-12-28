// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use axlauncher_network_spi::Network;

use super::{AiServer, CacheMode};
use crate::error::{AiError, SelectionError};
use crate::policy::{
    ApiKeyInput, AuthConfig, ProviderSelection, select_provider as select_from_policy,
    select_provider_uncached,
};
use crate::validation::is_valid_provider_id;

impl<N: Network + Sync> AiServer<N> {
    /// Resolves an API key input and provider fallback using the cached index,
    /// allowing configured custom providers to select without one.
    pub fn select_provider(
        &self,
        key: &ApiKeyInput,
        requested: &str,
        config: &AuthConfig,
    ) -> Result<ProviderSelection, AiError> {
        let requested = requested.trim();
        if !is_valid_provider_id(requested) {
            return Err(SelectionError::InvalidProviderId(requested.to_owned()).into());
        }
        let _read = self.cache_access(CacheMode::Read)?;
        let index = match self.store.read_index() {
            Ok((index, _)) => index,
            Err(index_error) => {
                return self.select_without_index(key, requested, config, index_error);
            }
        };
        Ok(select_from_policy(&index, key, requested, config)?)
    }

    fn select_without_index(
        &self,
        key: &ApiKeyInput,
        requested: &str,
        config: &AuthConfig,
        index_error: AiError,
    ) -> Result<ProviderSelection, AiError> {
        let configured = config
            .custom_providers
            .iter()
            .any(|provider| provider.id == requested);
        if !configured {
            return Err(index_error);
        }
        Ok(select_provider_uncached(key, requested, config)?)
    }
}
