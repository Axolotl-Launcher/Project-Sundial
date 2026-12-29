// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use crate::external::Failure;
use axlauncher_network_spi::auth::{ApiKey, AuthNetwork, Request};
use std::time::Duration;

/// Timeout for SakuraFrp profile requests.
const PROFILE_TIMEOUT: std::time::Duration = Duration::from_secs(15);
/// Endpoint for SakuraFrp user information.
const USER_INFO_URL: &str = "https://api.natfrp.com/v4/user/info";

pub(super) fn valid_key(value: &str) -> Result<ApiKey, Failure> {
    if value.len() > 4096 {
        return Err(Failure::InvalidKey);
    }
    ApiKey::new(value).ok_or(Failure::InvalidKey)
}

#[derive(serde::Deserialize)]
pub(super) struct UserInfo {
    pub(super) id: u64,
    pub(super) name: String,
    pub(super) ban: Option<serde::de::IgnoredAny>,
}

pub(super) async fn profile(network: &impl AuthNetwork, key: &ApiKey) -> Result<UserInfo, Failure> {
    let request = Request::new(USER_INFO_URL, "Axolotl")
        .with_bearer(key.expose_secret())
        .with_timeout(PROFILE_TIMEOUT)
        .with_response_limit(64 * 1024);
    let response = network
        .send(request)
        .await
        .map_err(|_| Failure::Unavailable)?;
    if crate::rooms::invalid_key(&response) {
        return Err(Failure::InvalidKey);
    }
    if response.status != 200 {
        return Err(Failure::Unavailable);
    }
    let info: UserInfo =
        serde_json::from_slice(&response.body).map_err(|_| Failure::Unavailable)?;
    if info.id == 0
        || info.name.trim().is_empty()
        || info.name.len() > 256
        || info.name.chars().any(char::is_control)
        || info.name.contains(key.expose_secret())
    {
        return Err(Failure::Unavailable);
    }
    Ok(info)
}
