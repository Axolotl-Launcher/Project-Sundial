// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Public player appearance for the selected profile. This request uses no login session.

use axlauncher_network::metadata::{MetadataHttp, MetadataMethod, MetadataResponse};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::Value;
use url::Url;
use uuid::Uuid;

use super::accounts::{Account, AccountId};
use crate::desktop::DesktopRuntime;

pub struct PlayerTextures {
    pub skin: Option<Vec<u8>>,
    pub slim: bool,
    pub cape: Option<Vec<u8>>,
}

pub struct SkinRequest {
    profile: Uuid,
    endpoint: Url,
}

impl SkinRequest {
    pub fn for_account(account: &Account) -> Option<Self> {
        let profile = account.id().uuid();
        let root = match account.id() {
            AccountId::Offline(_) => return None,
            AccountId::Microsoft(_) => "https://sessionserver.mojang.com".to_owned(),
            AccountId::Yggdrasil { .. } => {
                format!(
                    "{}/sessionserver",
                    account.server()?.url().trim_end_matches('/')
                )
            }
        };
        let endpoint = Url::parse(&format!(
            "{root}/session/minecraft/profile/{}",
            profile.simple()
        ))
        .ok()?;
        Some(Self { profile, endpoint })
    }

    pub fn load(self, runtime: &DesktopRuntime) -> Result<PlayerTextures, &'static str> {
        runtime.block_on(self.fetch())
    }

    async fn fetch(self) -> Result<PlayerTextures, &'static str> {
        let client = MetadataHttp::desktop("Axolotl Launcher").map_err(|_| "skin client")?;
        let data = get(&client, self.endpoint.clone(), "application/json").await?;
        let textures = self.parse(&data)?;
        let slim = textures["SKIN"]["metadata"]["model"] == "slim";
        let (skin, cape) = tokio::join!(
            self.texture(&client, &textures["SKIN"]),
            self.texture(&client, &textures["CAPE"])
        );
        Ok(PlayerTextures {
            skin: skin?,
            slim,
            cape: cape.unwrap_or_else(|error| {
                tracing::debug!(error, "Cape unavailable");
                None
            }),
        })
    }

    fn parse(&self, data: &[u8]) -> Result<Value, &'static str> {
        if data.len() > 65536 {
            return Err("oversized skin profile");
        }
        let profile: Value = serde_json::from_slice(data).map_err(|_| "invalid skin profile")?;
        if profile["id"]
            .as_str()
            .and_then(|id| Uuid::parse_str(id).ok())
            != Some(self.profile)
        {
            return Err("unexpected profile");
        }
        let property = profile["properties"]
            .as_array()
            .and_then(|entries| entries.iter().find(|entry| entry["name"] == "textures"));
        let Some(property) = property else {
            return Ok(Value::Null);
        };
        let encoded = property["value"].as_str().ok_or("missing skin property")?;
        let bytes = STANDARD
            .decode(encoded)
            .map_err(|_| "invalid skin property")?;
        let mut payload: Value = serde_json::from_slice(&bytes).map_err(|_| "invalid textures")?;
        if let Some(id) = payload["profileId"].as_str()
            && Uuid::parse_str(id).ok() != Some(self.profile)
        {
            return Err("unexpected texture owner");
        }
        Ok(payload["textures"].take())
    }

    async fn texture(
        &self,
        client: &MetadataHttp,
        entry: &Value,
    ) -> Result<Option<Vec<u8>>, &'static str> {
        let Some(raw) = entry["url"].as_str() else {
            return Ok(None);
        };
        let url = self.texture_url(raw).ok_or("invalid texture URL")?;
        let data = get(client, url, "image/png").await?;
        if data.len() > 1024 * 1024 {
            return Err("oversized texture");
        }
        Ok(Some(data))
    }

    fn texture_url(&self, raw: &str) -> Option<Url> {
        let mut url = Url::parse(raw).ok()?;
        if !url.username().is_empty() || url.password().is_some() {
            return None;
        }
        if url.host_str() != Some("textures.minecraft.net") || url.port().is_some() {
            return (self.endpoint.host_str() != Some("sessionserver.mojang.com")
                && self.endpoint.origin() == url.origin())
            .then_some(url);
        }
        let hash = url.path().strip_prefix("/texture/")?;
        if hash.is_empty() || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        url.set_scheme("https").ok()?;
        Some(url)
    }
}

async fn get(
    client: &MetadataHttp,
    url: Url,
    accept: &'static str,
) -> Result<Vec<u8>, &'static str> {
    let (_, response) = client
        .send(MetadataMethod::Get, url, accept)
        .await
        .map_err(|_| "profile connection failed")?;
    match response {
        Ok(MetadataResponse::Body(data)) => Ok(data),
        _ => Err("profile request failed"),
    }
}

#[cfg(test)]
#[path = "../../../../../tests/backend/core/src/desktop/accounts/skin.rs"]
mod tests;
