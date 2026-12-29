// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

//! Public player textures and the selected Microsoft profile’s cape inventory.

use axlauncher_network::metadata::{MetadataHttp, MetadataMethod, MetadataResponse};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::Value;
use url::Url;
use uuid::Uuid;

use super::accounts::{Account, AccountId, AccountKey, DesktopAccounts, SignInProxy};
use crate::desktop::DesktopRuntime;
pub use axlauncher_accounts::model::{SavedSkin, SkinEdit, Wardrobe};
use futures::{StreamExt, stream};

/// Origin of the Mojang session server.
const SESSION_SERVER_ORIGIN: &str = "https://sessionserver.mojang.com";

pub fn read_skin(path: &std::path::Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    axlauncher_storage::open_for_read(path)?
        .take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 1024 * 1024 {
        return Err(std::io::Error::other("Skin PNG exceeds 1 MiB"));
    }
    Ok(bytes)
}

pub struct PlayerTextures {
    pub skin: Option<Vec<u8>>,
    pub slim: bool,
    pub cape: Option<Vec<u8>>,
}

pub struct CapeTexture {
    pub id: Uuid,
    pub name: String,
    pub active: bool,
    pub png: Option<Vec<u8>>,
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
            AccountId::Microsoft(_) => SESSION_SERVER_ORIGIN.to_owned(),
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

    pub async fn capes(
        self,
        runtime: &DesktopRuntime,
        service: std::sync::Arc<DesktopAccounts>,
        key: AccountKey,
        proxy: Option<SignInProxy>,
    ) -> Result<Vec<CapeTexture>, String> {
        runtime
            .background(async move {
                let capes = service.capes(key, proxy).await?;
                let client = MetadataHttp::desktop(crate::BRAND_NAME).map_err(|_| "cape client")?;
                let requests = capes
                    .into_iter()
                    .map(|cape| self.cape_texture(&client, cape));
                Ok(stream::iter(requests).buffered(4).collect().await)
            })
            .await
            .map_err(|error| error.to_string())?
    }

    async fn cape_texture(
        &self,
        client: &MetadataHttp,
        cape: axlauncher_accounts::model::Cape,
    ) -> CapeTexture {
        let png = self
            .fetch_texture(client, &cape.url)
            .await
            .unwrap_or_else(|error| {
                tracing::debug!(error, "Cape preview unavailable");
                None
            });
        CapeTexture {
            id: cape.id,
            name: cape.alias,
            active: cape.state == "ACTIVE",
            png,
        }
    }

    pub async fn load(self, runtime: &DesktopRuntime) -> Result<PlayerTextures, &'static str> {
        runtime
            .background(self.fetch())
            .await
            .map_err(|error| match error {
                crate::desktop::BackgroundError::Closed => "Launcher is closing.",
                crate::desktop::BackgroundError::Failed(_) => "Skin request failed.",
            })?
    }

    async fn fetch(self) -> Result<PlayerTextures, &'static str> {
        let client = MetadataHttp::desktop(crate::BRAND_NAME).map_err(|_| "skin client")?;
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
        self.fetch_texture(client, raw).await
    }

    async fn fetch_texture(
        &self,
        client: &MetadataHttp,
        raw: &str,
    ) -> Result<Option<Vec<u8>>, &'static str> {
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
